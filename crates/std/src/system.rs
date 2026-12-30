//! The heap a program in this system actually uses: pages from syscall 37, and
//! the global allocator that lets a program use Rust's own `alloc`.
//!
//! The allocator itself knows nothing about syscalls - that is what lets the
//! same code be tested against the host's libc. This is the other half: the page
//! source that makes it real in a program, and the four calls a C program makes.
//!
//! The pages come back mapped in the calling process's own address space, so two
//! programs cannot reach each other's heap even if they guess an address. There
//! is one heap per program and no locking, which is honest for a system whose
//! programs are single-threaded today: the day a program has two threads, this
//! needs a lock and the test that says so.

use core::alloc::{GlobalAlloc, Layout};
use core::ptr::null_mut;

use crate::heap::{Heap, PageSource};

/// Maps `bytes` of anonymous, zeroed memory into this program's space. Syscall
/// 37: the length in rdi, the address back in rax, a negative error if it could
/// not be done.
pub fn map(bytes: usize) -> Option<*mut u8> {
    let result: i64;
    // SAFETY: the kernel maps the pages into this program's own space and
    // returns either an address or a negative errno. The registers the entry
    // clobbers are declared, so the compiler does not keep anything live in
    // them across the call.
    unsafe {
        core::arch::asm!(
            "syscall",
            inlateout("rax") 37u64 => result,
            in("rdi") bytes as u64,
            out("rcx") _,
            out("r11") _,
            out("rsi") _,
            out("rdx") _,
            out("r8") _,
            out("r9") _,
            out("r10") _,
        );
    }
    if result > 0 {
        Some(result as *mut u8)
    } else {
        None
    }
}

static mut SYSTEM: Heap = Heap::new(map as PageSource);

/// The program's heap.
pub fn heap() -> &'static mut Heap {
    // SAFETY: one thread per program, and this is the only way to reach it.
    unsafe { &mut *core::ptr::addr_of_mut!(SYSTEM) }
}

/// Rust's global allocator, over this heap. A program that links this crate can
/// use `Box`, `Vec` and the rest of `alloc` without knowing where the pages came
/// from, which is the point: the system's own layer, in the language's own shape.
struct System;

unsafe impl GlobalAlloc for System {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        heap()
            .allocate(layout)
            .map_or(null_mut(), |block| block.as_ptr())
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        heap()
            .allocate_zeroed(layout)
            .map_or(null_mut(), |block| block.as_ptr())
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if let Some(block) = core::ptr::NonNull::new(block) {
            heap().deallocate(block, layout);
        }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let block = match core::ptr::NonNull::new(block) {
            Some(block) => block,
            None => return null_mut(),
        };
        let new = match Layout::from_size_align(new_size, layout.align()) {
            Ok(new) => new,
            Err(_) => return null_mut(),
        };
        let moved = if new_size >= layout.size() {
            heap().grow(block, layout, new)
        } else {
            heap().shrink(block, layout, new)
        };
        moved.map_or(null_mut(), |block| block.as_ptr())
    }
}

#[global_allocator]
static ALLOCATOR: System = System;
