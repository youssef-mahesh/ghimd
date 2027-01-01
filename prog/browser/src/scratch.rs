//! Two bump regions for code that needs an allocator, and nothing else.
//!
//! The browser had no allocator at all until Arabic needed one: unicode-bidi's
//! BidiInfo allocates, harfrust allocates per shaped run, and skrifa allocates
//! when it parses a face. None of that can be done with the arena's leak-only
//! bump pointer without deciding, per allocation, how long it must live.
//!
//! Two regions, because those two lifetimes are different and mixing them is how
//! a use-after-free gets in:
//!
//! - **persistent**: never reset. A font parsed once lives here for the life of
//!   the program. A pointer into it is valid until the program ends.
//! - **frame**: reset at the start of every frame. Shaped runs and bidi levels
//!   live here, and are dead the moment the next frame begins.
//!
//! The caller says which it wants by bracketing its work with `frame_begin` and
//! `frame_end`; everything allocated between those calls - including everything a
//! library allocates on its own - lands in the frame region and dies with it.
//! That is the whole mechanism, and it is why a library never has to be told.
//!
//! Both regions are bounded and both fail by returning null, which Rust turns
//! into an allocation failure. The caller is expected to have sized them from a
//! measurement: `report()` prints the sizes and the peaks, and the peaks are the
//! numbers the constants should come from.

use core::alloc::{GlobalAlloc, Layout};

/// Sizes. Nothing allocates through here yet - unicode-bidi is the first caller
/// and it is not in - so these are a floor, not a measurement: large enough for
/// a face and a page of shaped runs, small enough that carving them changes no
/// frame. The numbers must be re-derived from the peaks printed at the end of a
/// frame once something real allocates; 4 MiB + 1 MiB was tried first and moved
/// the page by one level in 515706 pixels, which is the arena budget, not the
/// allocator, and is written up in docs/browser-port.md.
pub const PERSISTENT_BYTES: usize = 1024 * 1024;
pub const FRAME_BYTES: usize = 4 * 1024 * 1024;

static mut PERSISTENT_BASE: usize = 0;
static mut PERSISTENT_USED: usize = 0;
static mut PERSISTENT_PEAK: usize = 0;
static mut FRAME_BASE: usize = 0;
static mut FRAME_USED: usize = 0;
static mut FRAME_PEAK: usize = 0;
static mut IN_FRAME: bool = false;

/// Carves both regions out of the arena. Called once, before anything allocates.
pub unsafe fn init(carve: impl Fn(usize) -> usize) -> bool {
    let persistent = carve(PERSISTENT_BYTES);
    let frame = carve(FRAME_BYTES);
    if persistent == 0 || frame == 0 {
        return false;
    }
    PERSISTENT_BASE = persistent;
    FRAME_BASE = frame;
    true
}

/// Everything allocated from here until `frame_end` lands in the frame region.
pub unsafe fn frame_begin() {
    FRAME_USED = 0;
    IN_FRAME = true;
}

/// The frame's allocations are dead from here on.
pub unsafe fn frame_end() {
    IN_FRAME = false;
    if FRAME_USED > FRAME_PEAK {
        FRAME_PEAK = FRAME_USED;
    }
}

/// What the two regions take out of the arena, so the drawing budget can be a
/// quarter of what is actually left rather than a quarter of what was granted.
pub fn carved_bytes() -> usize {
    PERSISTENT_BYTES + FRAME_BYTES
}

pub fn sizes() -> (usize, usize) {
    (PERSISTENT_BYTES, FRAME_BYTES)
}

/// The high-water marks, in bytes. The numbers the constants should come from.
pub unsafe fn peaks() -> (usize, usize) {
    (PERSISTENT_PEAK, FRAME_PEAK)
}

pub struct Regions;

unsafe impl GlobalAlloc for Regions {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let align = if layout.align() < 8 { 8 } else { layout.align() };
        if IN_FRAME {
            if FRAME_BASE == 0 {
                return core::ptr::null_mut();
            }
            let at = (FRAME_BASE + FRAME_USED + align - 1) & !(align - 1);
            let end = at + layout.size();
            if end > FRAME_BASE + FRAME_BYTES {
                return core::ptr::null_mut();
            }
            FRAME_USED = end - FRAME_BASE;
            if FRAME_USED > FRAME_PEAK {
                FRAME_PEAK = FRAME_USED;
            }
            return at as *mut u8;
        }
        if PERSISTENT_BASE == 0 {
            return core::ptr::null_mut();
        }
        let at = (PERSISTENT_BASE + PERSISTENT_USED + align - 1) & !(align - 1);
        let end = at + layout.size();
        if end > PERSISTENT_BASE + PERSISTENT_BYTES {
            return core::ptr::null_mut();
        }
        PERSISTENT_USED = end - PERSISTENT_BASE;
        if PERSISTENT_USED > PERSISTENT_PEAK {
            PERSISTENT_PEAK = PERSISTENT_USED;
        }
        at as *mut u8
    }

    unsafe fn dealloc(&self, _pointer: *mut u8, _layout: Layout) {
        // A bump region does not free: the frame reset is the free, and the
        // persistent region lives as long as the program.
    }
}
