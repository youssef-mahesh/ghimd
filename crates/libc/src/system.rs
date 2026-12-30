//! The heap a program in this system actually uses: pages from syscall 37.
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

/// `malloc`, over the program's heap.
pub fn malloc(size: usize) -> *mut u8 {
    heap().malloc(size)
}

/// `calloc`, over the program's heap.
pub fn calloc(count: usize, size: usize) -> *mut u8 {
    heap().calloc(count, size)
}

/// `realloc`, over the program's heap.
pub fn realloc(block: *mut u8, size: usize) -> *mut u8 {
    heap().realloc(block, size)
}

/// `free`, over the program's heap.
pub fn free(block: *mut u8) {
    heap().free(block)
}
