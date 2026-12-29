//! The desktop, as a program.
//!
//! It links the same crates the kernel's copy of the desktop links - the kit,
//! the glass, the widgets, the desktop itself - and none of the kernel. That
//! is the whole point of the split: the desktop was always a library that knew
//! only the ABI, and this is it being compiled as something the machine can
//! load rather than something the machine calls into.
//!
//! For now it proves the image: it builds, it has the shape a loader wants,
//! and it says so. The next step is the surface it draws on.

#![no_std]
#![no_main]

use core::arch::asm;

/// DEBUG_WRITE, number 60: pointer in rdi, length in rsi.
fn debug_write(text: &[u8]) {
    unsafe {
        asm!(
            "syscall",
            in("rax") 60u64,
            in("rdi") text.as_ptr() as u64,
            in("rsi") text.len() as u64,
            in("rdx") 0u64,
            out("rcx") _,
            out("r11") _,
        );
    }
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    // Named so that a link failure is a link failure and not a mystery: if the
    // desktop's own code is not in the image, this does not compile. These are
    // the desktop's own pieces - its window count, its rim geometry, its
    // layout arithmetic - reached from a program that has no kernel in it.
    let windows = desktop::WINDOW_COUNT;
    let rim = desktop::RIM_LIFT_FOCUSED;
    let mut order: [usize; desktop::WINDOW_COUNT] = [0; desktop::WINDOW_COUNT];
    desktop::raise_to_top(&mut order, 1);
    let mut line = gfx::fmt::Buf::new();
    line.push_str("desktop: ")
        .push_u64(windows as u64)
        .push_str(" windows, rim ")
        .push_u64(rim as u64)
        .push_str(", top ")
        .push_u64(order[0] as u64)
        .push_str("\n");
    debug_write(line.as_str().as_bytes());
    unsafe {
        asm!("syscall", in("rax") 0u64, in("rdi") 0u64, out("rcx") _, out("r11") _);
        asm!("ud2", options(noreturn));
    }
}

#[panic_handler]
fn panicked(_: &core::panic::PanicInfo) -> ! {
    debug_write(b"desktop: panicked\n");
    unsafe {
        asm!("syscall", in("rax") 0u64, in("rdi") 1u64, out("rcx") _, out("r11") _);
        asm!("ud2", options(noreturn));
    }
}
