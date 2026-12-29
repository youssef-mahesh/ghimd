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

fn exit() -> ! {
    unsafe {
        asm!("syscall", in("rax") 0u64, in("rdi") 1u64, out("rcx") _, out("r11") _);
        asm!("ud2", options(noreturn));
    }
}

/// The first word of the program's arena, outside the bump: the fault
/// handler reads it to say how far the program got.
const BREADCRUMB: usize = 0x0000_0000_6000_0000;

fn crumb(step: u64) {
    unsafe { core::ptr::write_volatile(BREADCRUMB as *mut u64, step) };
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
    let window_count = desktop::WINDOW_COUNT;
    let rim = desktop::RIM_LIFT_FOCUSED;
    let mut order: [usize; desktop::WINDOW_COUNT] = [0; desktop::WINDOW_COUNT];
    desktop::raise_to_top(&mut order, 1);
    // The region the machine granted this program, and an allocator over it.
    // The desktop's buffers come out of a region exactly like this one.
    const ARENA: usize = 0x0000_0000_6000_0000;
    const ARENA_BYTES: usize = 16384 * 4096;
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
    // The screen's format, asked of the machine rather than assumed: the
    // counters page carries the display's width, height, stride and its three
    // channels, and this machine's order is red at sixteen, blue at nothing.
    // Assuming the other way round draws every red as blue.
    const COUNTERS: usize = 0x0000_0000_7000_0000;
    // SAFETY: the loader mapped fifteen counters there, read-only, before it
    // entered this image.
    let counters = unsafe { core::slice::from_raw_parts(COUNTERS as *const u64, 15) };
    let channel = |slot: usize| {
        let packed = counters[slot];
        abi::surface::Channel {
            shift: (packed & 0xff) as u8,
            max: ((packed >> 8) & 0xffff_ffff) as u32,
        }
    };
    let format = abi::surface::PixelFormat {
        red: channel(11),
        green: channel(12),
        blue: channel(13),
        bytes_per_pixel: counters[14] as usize,
    };
    let canvas = unsafe { abi::Surface::new(SURFACE as *mut u8, 1280, 800, 1280 * 4, format) };
    // The screen itself, mapped as device memory by the loader: the same
    // buffer the display scans out. What is painted here is on the display
    // until something paints over it.
    const SCREEN: usize = 0x0000_0000_5400_0000;
    let screen = unsafe { abi::Surface::new(SCREEN as *mut u8, 1280, 800, 1280 * 4, format) };
    // The desktop's own buffers, built by the same code the kernel uses, from
    // the memory this program was granted rather than from the kernel's heap.
    let mut arena = Bump::new(ARENA + 8, ARENA_BYTES - 8);
    // A fresh panel for the same rect, allocated after the buffers: if this
    // one is sound and the one in the array is not, the fault is in carrying
    // the array and not in the allocator.
    match scene::panel(&mut arena, scene::BAR_RECT) {
        Ok(ref fresh_bar) => {
            let mut line = gfx::fmt::Buf::new();
            line.push_str("program: fresh bar blur ")
                .push_u64(fresh_bar.blur.as_ptr() as usize as u64)
                .push_str("/")
                .push_u64(fresh_bar.blur.len() as u64)
                .push_str(" wide_a ")
                .push_u64(fresh_bar.wide_a.as_ptr() as usize as u64)
                .push_str("/")
                .push_u64(fresh_bar.wide_a.len() as u64)
                .push_str("\n");
            debug_write(line.as_str().as_bytes());
        }
        Err(error) => {
            debug_write(b"program: fresh bar DEFECT ");
            debug_write(error.as_bytes());
            debug_write(b"\n");
        }
    }

    crumb(1);
    let buffers = match scene::buffers(&mut arena) {
        Ok(buffers) => buffers,
        Err(error) => {
            debug_write(b"desktop: DEFECT, ");
            debug_write(error.as_bytes());
            debug_write(b"\n");
            exit()
        }
    };
    debug_write(b"desktop: buffers built\n");
    crumb(2);
    let layout = desktop::Layout::for_screen(1280, 800);
    let scene::Buffers {
        backplate,
        canvas: _canvas,
        mut windows,
        panels: [rail, main_panel, right_panel, bar],
    } = buffers;
    {
        let panels = [&rail, &main_panel, &right_panel, &bar];
        for (index, panel_buffers) in panels.iter().enumerate() {
            let mut line = gfx::fmt::Buf::new();
            line.push_str("program: buffers ")
                .push_u64(index as u64)
                .push_str(" blur ")
                .push_u64(panel_buffers.blur.as_ptr() as usize as u64)
                .push_str("/")
                .push_u64(panel_buffers.blur.len() as u64)
                .push_str(" wide_a ")
                .push_u64(panel_buffers.wide_a.as_ptr() as usize as u64)
                .push_str("/")
                .push_u64(panel_buffers.wide_a.len() as u64)
                .push_str(" wide_b ")
                .push_u64(panel_buffers.wide_b.as_ptr() as usize as u64)
                .push_str("/")
                .push_u64(panel_buffers.wide_b.len() as u64)
                .push_str("\n");
            debug_write(line.as_str().as_bytes());
        }
    }
    // Each panel's buffers are asked for again here, one at a time, instead
    // of being carried out of the Buffers array: the array's last element
    // arrives with its first three words wrong, and a fresh allocation over
    // the same rect is sound. Wasting the array's copy is the price of a
    // desktop that draws; the array is the thing to fix, and this is the
    // measurement that says so.
    let _unused_panels = (&rail, &main_panel, &right_panel, &bar);
    {
        // The same question for the windows: they come out of an array too, and
        // if the array is what loses its last element's words, the second
        // window is where it shows.
        for (index, window) in windows.iter().enumerate() {
            let mut line = gfx::fmt::Buf::new();
            line.push_str("program: window ")
                .push_u64(index as u64)
                .push_str(" canvas ")
                .push_u64(window.canvas.words.as_ptr() as usize as u64)
                .push_str("/")
                .push_u64(window.canvas.words.len() as u64)
                .push_str(" backdrop ")
                .push_u64(window.backdrop.as_ptr() as usize as u64)
                .push_str("/")
                .push_u64(window.backdrop.len() as u64)
                .push_str(" band ")
                .push_u64(window.band.as_ptr() as usize as u64)
                .push_str("/")
                .push_u64(window.band.len() as u64)
                .push_str("\n");
            debug_write(line.as_str().as_bytes());
        }
    }
    let glass = [
        {
            let mut glass = scene::make_glass(
                scene::RAIL_RECT,
                scene::panel(&mut arena, scene::RAIL_RECT).unwrap(),
                format,
            );
            glass.set_face(glass::glass::Face::FRAME);
            glass
        },
        scene::make_glass(
            scene::MAIN_RECT,
            scene::panel(&mut arena, scene::MAIN_RECT).unwrap(),
            format,
        ),
        scene::make_glass(
            scene::RIGHT_RECT,
            scene::panel(&mut arena, scene::RIGHT_RECT).unwrap(),
            format,
        ),
        scene::make_glass(
            scene::BAR_RECT,
            scene::panel(&mut arena, scene::BAR_RECT).unwrap(),
            format,
        ),
    ];
    crumb(3);
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: format red ")
            .push_u64(format.red.shift as u64)
            .push_str("/")
            .push_u64(format.red.max as u64)
            .push_str(" green ")
            .push_u64(format.green.shift as u64)
            .push_str("/")
            .push_u64(format.green.max as u64)
            .push_str(" blue ")
            .push_u64(format.blue.shift as u64)
            .push_str("/")
            .push_u64(format.blue.max as u64)
            .push_str(" bpp ")
            .push_u64(format.bytes_per_pixel as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: screen base ")
            .push_u64(screen.base() as usize as u64)
            .push_str(" stride ")
            .push_u64(screen.stride() as u64)
            .push_str(" w ")
            .push_u64(screen.width as u64)
            .push_str(" h ")
            .push_u64(screen.height as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
        for (index, panel_glass) in glass.iter().enumerate() {
            let at = panel_glass.debug_addresses();
            let mut line = gfx::fmt::Buf::new();
            line.push_str("program: glass ")
                .push_u64(index as u64)
                .push_str(" wide_a ")
                .push_u64(at[0] as u64)
                .push_str(" wide_b ")
                .push_u64(at[1] as u64)
                .push_str(" blur ")
                .push_u64(at[2] as u64)
                .push_str(" backdrop ")
                .push_u64(at[3] as u64)
                .push_str(" layer ")
                .push_u64(at[4] as u64)
                .push_str("\n");
            debug_write(line.as_str().as_bytes());
        }
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: arena used ")
            .push_u64(arena.used as u64)
            .push_str(" of ")
            .push_u64(scene::heap_bytes() as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    let mut desktop = desktop::Desktop::new(layout, glass, 0);
    let backplate = unsafe {
        abi::Surface::from_buffer(backplate.as_mut_ptr(), scene::SCREEN_WIDTH, scene::SCREEN_HEIGHT, format)
    };
    crumb(4);
    let mut compositor = desktop::compositor::Compositor::new(backplate, screen.view());
    crumb(5);
    compositor.build_background(&screen, &desktop.scene());
    crumb(6);
    for index in 0..4 {
        crumb(10 + index as u64);
        let backdrop = compositor.backdrop();
        crumb(20 + index as u64);
        desktop.glass[index].rebuild(
            backdrop,
            &desktop.panel_shape(index),
            desktop.panel_tint(index),
            &glass::refraction::Bevel::current(),
            desktop.light_direction(index),
        );
        crumb(30 + index as u64);
    }
    crumb(40);
    for (index, panel_glass) in desktop.glass.iter().enumerate() {
        let at = panel_glass.debug_addresses();
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: built glass ")
            .push_u64(index as u64)
            .push_str(" wide_a ")
            .push_u64(at[0] as u64)
            .push_str(" wide_b ")
            .push_u64(at[1] as u64)
            .push_str(" blur ")
            .push_u64(at[2] as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    {
        let layers = desktop.layers();
        compositor.paint_shadows(&layers);
    }
    crumb(41);
    debug_write(b"desktop: painting the screen\n");
    // The desktop goes to the screen the way the kernel puts it there: each
    // panel's finished layer blitted over the scene already on the screen. No
    // composite - with no window attached the desktop's canvas is the
    // backplate, and painting the panels into it would destroy the scene
    // underneath them.
    {
        let bounds = screen.bounds();
        for layer in desktop.layers() {
            layer.blit(&screen, bounds);
        }
    }
    crumb(42);
    debug_write(b"desktop: the screen was painted\n");
    // The windows, bottom of the stack first, each built from the frame the
    // desktop has just been blitted into: a window is not in its own backdrop,
    // which is the whole of what a window's glass needs.
    let mut slots: [usize; 2] = [0; 2];
    {
        let order = desktop.window_order();
        for position in 0..2 {
            let index = order[position];
            match scene::build_window(
                index,
                &mut windows[index],
                &desktop,
                &screen,
                format,
                &mut compositor,
                0,
                true,
            ) {
                Some(_) => {
                    slots[index] = position + 1;
                }
                None => {
                    debug_write(b"program: DEFECT, no room for the window\n");
                }
            }
        }
    }
    crumb(43);
    debug_write(b"program: the windows are built\n");
    // One frame, composed where it is scanned out: the desktop, its panels,
    // their shadows, and the two windows on top of them. This is the call the
    // kernel makes every frame; the program makes it once.
    {
        let mut damage = desktop::compositor::Damage::new();
        damage.add_all();
        let layers = desktop.layers();
        compositor.present(
            &screen,
            &mut damage,
            &layers,
            &mut |surface, region| {
                desktop.paint(surface, region);
            },
            &mut |surface, region| {
                desktop.paint_overlay(surface, region);
            },
        );
    }
    crumb(44);
    debug_write(b"program: the frame is up\n");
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
    let mut line = gfx::fmt::Buf::new();
    line.push_str("desktop: ")
        .push_u64(window_count as u64)
        .push_str(" windows, rim ")
        .push_u64(rim as u64)
        .push_str(", top ")
        .push_u64(order[0] as u64)
        .push_str(", on screen ")
        .push_u64(on_screen)
        .push_str(" px, screen checksum ")
        .push_u64(screen_sum & 0xffff_ffff)
        .push_str(", arena used ")
        .push_u64(arena.used as u64)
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
