//! Building a desktop's buffers, on either side of the boundary.
//!
//! The kernel's copy of the desktop and the program's copy need the same
//! buffers made the same way: the backplate, the canvas, a canvas per window,
//! the shadow and the bevel band, four panel surfaces. The only thing that
//! differs is where the memory comes from - the kernel's heap, or a region the
//! loader granted a program - so that is the only thing this crate asks about.
//!
//! When the program draws the whole desktop and the kernel paints nothing,
//! this crate is what both of them already share, and the kernel's copy can be
//! deleted rather than rewritten.

#![no_std]

use abi::surface::Rect;
use desktop::Layout;
use glass::glass as glass_kit;
use glass::glass::GlassBuffers;

/// Where a buffer comes from. Two methods, because a canvas is words and a
/// shadow's alpha ramp is bytes, and an allocator that cannot say how many
/// bytes it has left is an allocator that will hand out overlapping slices.
pub trait Arena {
    fn words(&mut self, len: usize) -> Option<&'static mut [u32]>;
    fn bytes(&mut self, len: usize, align: usize) -> Option<&'static mut [u8]>;
}

// The buffers a desktop draws into: the backplate, the canvas, a canvas and a
// frame per window, and a surface per panel. Moved here from the kernel's copy
// so that the program that will draw the desktop gets the same ones made the
// same way, from its own memory.
//
// Nothing here says where the memory comes from: an Arena is the kernel's arena
// on one side and a region a program was granted on the other.

pub const RAIL_RECT: Rect = desktop::DESIGN_RAIL;
pub const MAIN_RECT: Rect = desktop::DESIGN_MAIN;
pub const RIGHT_RECT: Rect = desktop::DESIGN_RIGHT;
pub const BAR_RECT: Rect = desktop::DESIGN_BAR;

pub const SCREEN_WIDTH: usize = Layout::DESIGN_WIDTH as usize;
pub const SCREEN_HEIGHT: usize = Layout::DESIGN_HEIGHT as usize;

// ---------------------------------------------------------------------------
// The buffers. Everything the renderer needs is static: there is no allocator.
// ---------------------------------------------------------------------------

pub const fn backdrop_pixels(rect: Rect) -> usize {
    let (width, height) = glass_kit::backdrop_size(rect.w, rect.h);
    width * height
}

pub const fn blur_pixels(rect: Rect) -> usize {
    let (width, height) = glass_kit::blur_size(rect.w, rect.h);
    width * height
}

pub const fn layer_pixels(rect: Rect) -> usize {
    let (width, height) = glass_kit::layer_size(rect.w, rect.h);
    width * height
}

pub const fn shadow_pixels(rect: Rect) -> usize {
    let (width, height) = glass_kit::shadow_size(rect.w, rect.h);
    width * height
}

/// Everything the renderer draws into, claimed from the kernel's heap once at
/// startup and owned from then on. The only global mutable pointer left in the
/// system is the fault screen's framebuffer, which the handler needs before it
/// has any context; the README says why that one stays.
pub struct Buffers {
    pub backplate: &'static mut [u32],
    pub canvas: Canvas,
    pub windows: [WindowBuffers; WINDOW_COUNT],
    pub panels: [GlassBuffers; 4],
}

/// One window's memory: the canvas it draws itself into, the frame under it at
/// a quarter scale, the sharp frame around its edge for the bevel, and the
/// shadow it casts. The shadow leaves this struct the first time the window is
/// placed - the compositor owns it from then on - so it is an `Option` here and
/// `None` after the window is on screen.
pub struct WindowBuffers {
    pub canvas: Canvas,
    pub shadow: Option<&'static mut [u8]>,
    /// The shadow's mask at full resolution, a byte a pixel: the bilinear
    /// sample paid once when the window is placed instead of once per damaged
    /// region per frame.
    pub shadow_alpha: Option<&'static mut [u8]>,
    /// The frame under the window, downsampled by four and blurred. A window
    /// samples what is behind it, and what is behind it is the composited
    /// frame, so this is a copy of that frame taken before the window is
    /// painted - the window is not in its own backdrop.
    pub backdrop: &'static mut [u32],
    /// The window's bevel band samples the sharp frame outside its own edge, so
    /// it needs the frame at full resolution with the same margin a panel's
    /// backdrop has.
    pub band: &'static mut [u32],
}

/// A window's canvas: the pixels it draws itself into, and the size it was made
/// at.
///
/// Handed out as a value rather than a bare pointer on purpose. One function
/// knows how a canvas is made, so the day a window's canvas has to be memory
/// another process can map, this is the only place that changes - and not three
/// places that each spelled out an allocation.
pub struct Canvas {
    pub words: &'static mut [u32],
    pub width: usize,
    pub height: usize,
}

pub fn make_canvas<A: Arena>(
    arena: &mut A,
    width: usize,
    height: usize,
) -> Result<Canvas, &'static str> {
    let words = arena
        .words(width * height)
        .ok_or("buffers: the heap ran out")?;
    Ok(Canvas {
        words,
        width,
        height,
    })
}

/// The windows that sit over the desktop. Where they start is the desktop's
/// decision, not this file's: the rectangles come from one place so a buffer
/// and the window it holds cannot disagree about how big it is.
pub const WINDOW_COUNT: usize = desktop::WINDOW_COUNT;
pub const WINDOW_W: [usize; WINDOW_COUNT] = [
    desktop::WINDOW_START[0].w as usize,
    desktop::WINDOW_START[1].w as usize,
];
pub const WINDOW_H: [usize; WINDOW_COUNT] = [
    desktop::WINDOW_START[0].h as usize,
    desktop::WINDOW_START[1].h as usize,
];
pub const WINDOW_RECTS: [Rect; WINDOW_COUNT] = desktop::WINDOW_START;
pub const WINDOW_RADIUS: i32 = 26;

pub const fn panel_words(rect: Rect) -> usize {
    // The blurred result at a byte a channel, and the two linear-light working
    // surfaces at two bytes a channel, which is four words a pixel each.
    blur_pixels(rect) * 5 + backdrop_pixels(rect) + layer_pixels(rect)
}

pub const fn panel_shadow(rect: Rect) -> usize {
    shadow_pixels(rect)
}

/// Exactly what `buffers` asks for, so a short heap is caught at claim time
/// rather than half-way through the first frame.
/// How much smaller than the window the backdrop is kept: four to one, the same
/// downsample the panels use, so a blur radius means the same thing on both.
pub const WINDOW_DOWN: usize = 4;
pub const WINDOW_SMALL_W: [usize; WINDOW_COUNT] = [
    WINDOW_W[0] / WINDOW_DOWN,
    WINDOW_W[1] / WINDOW_DOWN,
];
pub const WINDOW_SMALL_H: [usize; WINDOW_COUNT] = [
    WINDOW_H[0] / WINDOW_DOWN,
    WINDOW_H[1] / WINDOW_DOWN,
];

/// The window's bevel band: the window plus the backdrop margin on every side,
/// at full resolution.
pub const WINDOW_MARGIN: usize = 22;
pub const WINDOW_BAND_W: [usize; WINDOW_COUNT] = [
    WINDOW_W[0] + 2 * WINDOW_MARGIN,
    WINDOW_W[1] + 2 * WINDOW_MARGIN,
];
pub const WINDOW_BAND_H: [usize; WINDOW_COUNT] = [
    WINDOW_H[0] + 2 * WINDOW_MARGIN,
    WINDOW_H[1] + 2 * WINDOW_MARGIN,
];

pub const fn heap_bytes() -> usize {
    let mut window_words = 0;
    let mut index = 0;
    while index < WINDOW_COUNT {
        window_words += WINDOW_W[index] * WINDOW_H[index]
            + WINDOW_SMALL_W[index] * WINDOW_SMALL_H[index]
            + WINDOW_BAND_W[index] * WINDOW_BAND_H[index];
        index += 1;
    }
    let words = SCREEN_WIDTH * SCREEN_HEIGHT * 2
        + window_words
        + panel_words(RAIL_RECT)
        + panel_words(MAIN_RECT)
        + panel_words(RIGHT_RECT)
        + panel_words(BAR_RECT);
    let shadow = panel_shadow(RAIL_RECT)
        + panel_shadow(MAIN_RECT)
        + panel_shadow(RIGHT_RECT)
        + panel_shadow(BAR_RECT)
        + shadow_pixels(WINDOW_RECTS[0]) * 17
        + shadow_pixels(WINDOW_RECTS[1]) * 17;
    // Words are handed out eight-byte aligned, so an odd count costs one more
    // word than it says. The claim has to round the same way or the check below
    // fires on a rect whose word count happens to be odd.
    let words = (words + 1) / 2 * 2;
    // And the byte slices are handed out eight-byte aligned as well, so the
    // whole claim rounds up once more.
    let bytes = words * 4 + shadow;
    // Every slice is handed out eight-byte aligned, so the running total can
    // sit up to seven bytes above the sum of the sizes, once per slice. A few
    // slices of slack keeps the claim above the buffers without the check
    // becoming a tautology.
    (bytes + 7) / 8 * 8 + 32
}

pub fn panel<A: Arena>(arena: &mut A, rect: Rect) -> Result<GlassBuffers, &'static str> {
    let short = "buffers: the heap ran out";
    Ok(GlassBuffers {
        blur: arena.words(blur_pixels(rect)).ok_or(short)?,
        wide_a: arena.words(blur_pixels(rect) * 2).ok_or(short)?,
        wide_b: arena.words(blur_pixels(rect) * 2).ok_or(short)?,
        backdrop: arena.words(backdrop_pixels(rect)).ok_or(short)?,
        layer: arena.words(layer_pixels(rect)).ok_or(short)?,
        shadow: arena.bytes(panel_shadow(rect), 1).ok_or(short)?,
    })
}

pub fn buffers<A: Arena>(arena: &mut A) -> Result<Buffers, &'static str> {
    let short = "buffers: the heap ran out";
    let backplate = arena.words(SCREEN_WIDTH * SCREEN_HEIGHT).ok_or(short)?;
    let canvas = make_canvas(arena, SCREEN_WIDTH, SCREEN_HEIGHT)?;
    let mut windows = [
        WindowBuffers {
            canvas: make_canvas(arena, 1, 1)?,
            shadow: None,
            shadow_alpha: None,
            backdrop: &mut [],
            band: &mut [],
        },
        WindowBuffers {
            canvas: make_canvas(arena, 1, 1)?,
            shadow: None,
            shadow_alpha: None,
            backdrop: &mut [],
            band: &mut [],
        },
    ];
    let mut index = 0;
    while index < WINDOW_COUNT {
        windows[index] = WindowBuffers {
            canvas: make_canvas(arena, WINDOW_W[index], WINDOW_H[index])?,
            shadow: Some(
                arena.bytes(shadow_pixels(WINDOW_RECTS[index]), 1)
                    .ok_or(short)?,
            ),
            shadow_alpha: Some(
                arena.bytes(shadow_pixels(WINDOW_RECTS[index]) * 16, 1)
                    .ok_or(short)?,
            ),
            backdrop: arena
                .words(WINDOW_SMALL_W[index] * WINDOW_SMALL_H[index])
                .ok_or(short)?,
            band: arena
                .words(WINDOW_BAND_W[index] * WINDOW_BAND_H[index])
                .ok_or(short)?,
        };
        index += 1;
    }
    let panels = [
        panel(arena, RAIL_RECT)?,
        panel(arena, MAIN_RECT)?,
        panel(arena, RIGHT_RECT)?,
        panel(arena, BAR_RECT)?,
    ];
    Ok(Buffers {
        backplate,
        canvas,
        windows,
        panels,
    })
}

