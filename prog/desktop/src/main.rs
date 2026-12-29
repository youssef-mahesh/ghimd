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

/// Sixteen hex digits, for a number the kernel can read off the log.
/// The region the loader granted this program, with a bump allocator over it:
/// the same two methods the kernel's heap offers, which is all the buffer code
/// asks for.
struct Bump {
    base: usize,
    len: usize,
    used: usize,
}

impl Bump {
    fn new(base: usize, len: usize) -> Self {
        Bump { base, len, used: 0 }
    }
}

impl scene::Arena for Bump {
    fn bytes(&mut self, len: usize, align: usize) -> Option<&'static mut [u8]> {
        let start = (self.used + align - 1) & !(align - 1);
        let end = start.checked_add(len)?;
        if end > self.len {
            return None;
        }
        self.used = end;
        // SAFETY: inside the region the loader mapped writable, and the bump
        // only moves up, so no two slices overlap.
        Some(unsafe { core::slice::from_raw_parts_mut((self.base + start) as *mut u8, len) })
    }

    fn words(&mut self, len: usize) -> Option<&'static mut [u32]> {
        let bytes = self.bytes(len.checked_mul(4)?, 4)?;
        // SAFETY: four-byte aligned and a multiple of four long.
        Some(unsafe { core::slice::from_raw_parts_mut(bytes.as_mut_ptr() as *mut u32, len) })
    }
}

fn hex(value: u64) {
    let digits = b"0123456789ABCDEF";
    let mut out = [0u8; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = digits[((value >> ((15 - index) * 4)) & 0xf) as usize];
    }
    debug_write(&out);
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
    // The region the machine granted this program, and an allocator over it.
    // The desktop's buffers come out of a region exactly like this one.
    const ARENA: usize = 0x0000_0000_6000_0000;
    const ARENA_BYTES: usize = 8192 * 4096;
    let mut bump = 0usize;
    let mut sum = 0u64;
    for round in 0..3u8 {
        let start = bump;
        if start + 4096 > ARENA_BYTES {
            debug_write(b"desktop: DEFECT, the arena refused an allocation\n");
            break;
        }
        bump = start + 4096;
        // SAFETY: inside the region the loader mapped writable for this
        // program, and the bump only moves up.
        let slice = unsafe {
            core::slice::from_raw_parts_mut((ARENA + start) as *mut u8, 4096)
        };
        for (index, byte) in slice.iter_mut().enumerate() {
            *byte = (index as u8).wrapping_add(round).wrapping_mul(7);
        }
        for (index, byte) in slice.iter().enumerate() {
            sum += (*byte as u64) ^ (index as u64 & 0xff);
        }
    }
    // The surface: written at its first byte, its last byte, and its middle,
    // to show the region is there and that the size is what it says.
    const SURFACE: usize = 0x0000_0000_5800_0000;
    const SURFACE_BYTES: usize = 1280 * 800 * 4;
    let mut surface_sum = 0u64;
    for at in [0usize, SURFACE_BYTES / 2, SURFACE_BYTES - 4] {
        // SAFETY: inside the region the loader mapped for this program.
        let word = (SURFACE + at) as *mut u32;
        unsafe { core::ptr::write_volatile(word, 0x11223344) };
        surface_sum += unsafe { core::ptr::read_volatile(word) } as u64;
    }
    // The desktop's own backdrop, drawn by the desktop's own code, into a
    // surface this program was granted. The format is the order the fast path
    // is written for; get it wrong and every pixel takes the generic route.
    let format = abi::surface::PixelFormat {
        red: abi::surface::Channel::new(0, 8),
        green: abi::surface::Channel::new(8, 8),
        blue: abi::surface::Channel::new(16, 8),
        bytes_per_pixel: 4,
    };
    let canvas = unsafe { abi::Surface::new(SURFACE as *mut u8, 1280, 800, 1280 * 4, format) };
    // The screen itself, mapped as device memory by the loader: the same
    // buffer the display scans out. What is painted here is on the display
    // until something paints over it.
    const SCREEN: usize = 0x0000_0000_5400_0000;
    let screen = unsafe { abi::Surface::new(SCREEN as *mut u8, 1280, 800, 1280 * 4, format) };
    // The desktop's own buffers, built by the same code the kernel uses, from
    // the memory this program was granted rather than from the kernel's heap.
    let mut arena = Bump::new(ARENA, ARENA_BYTES);
    match scene::buffers(&mut arena) {
        Ok(_buffers) => {
            debug_write(b"desktop: buffers built, bytes used 0X");
            hex(arena.used as u64);
            debug_write(b"\n");
        }
        Err(error) => {
            debug_write(b"desktop: DEFECT, ");
            debug_write(error.as_bytes());
            debug_write(b"\n");
        }
    }
    debug_write(b"desktop: painting the screen\n");
    glass::backdrop::paint_scene(&screen, abi::Rect::new(0, 0, 1280, 800));
    let mut on_screen = 0u64;
    let mut screen_sum = 0u64;
    // SAFETY: the loader mapped the screen for this program, 1280 x 800 words.
    let words = unsafe { core::slice::from_raw_parts(SCREEN as *const u32, 1280 * 800) };
    for (index, word) in words.iter().enumerate() {
        screen_sum = screen_sum.wrapping_add((*word as u64) ^ (index as u64 & 0xffff));
        if *word != 0 {
            on_screen += 1;
        }
    }
    debug_write(b"desktop: the screen was painted\n");
    debug_write(b"desktop: painting the backdrop\n");
    glass::backdrop::paint_scene(&canvas, abi::Rect::new(0, 0, 1280, 800));
    debug_write(b"desktop: painted\n");
    let mut lit = 0u64;
    let mut checksum = 0u64;
    // SAFETY: the surface is this program's own memory, 1280 x 800 words.
    let words = unsafe { core::slice::from_raw_parts(SURFACE as *const u32, 1280 * 800) };
    for (index, word) in words.iter().enumerate() {
        checksum = checksum.wrapping_add((*word as u64) ^ (index as u64 & 0xffff));
        if *word != 0 {
            lit += 1;
        }
    }
    let mut line = gfx::fmt::Buf::new();
    line.push_str("desktop: ")
        .push_u64(windows as u64)
        .push_str(" windows, rim ")
        .push_u64(rim as u64)
        .push_str(", top ")
        .push_u64(order[0] as u64)
        .push_str(", on screen ")
        .push_u64(on_screen)
        .push_str(" px, screen checksum ")
        .push_u64(screen_sum & 0xffff_ffff)
        .push_str(", backdrop ")
        .push_u64(lit)
        .push_str(" px, checksum ")
        .push_u64(checksum & 0xffff_ffff)
        .push_str(", surface sum ")
        .push_u64(surface_sum)
        .push_str(", arena sum ")
        .push_u64(sum)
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
