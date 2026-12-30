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

use abi::surface::{Rect, Surface};
use desktop::compositor::{Compositor, Damage};
use desktop::Desktop;
use desktop::Layout;
use glass::glass as glass_kit;
use glass::glass::{Glass, GlassBuffers};
use glass::refraction::Bevel;

/// Where a buffer comes from. Two methods, because a canvas is words and a
/// shadow's alpha ramp is bytes, and an allocator that cannot say how many
/// bytes it has left is an allocator that will hand out overlapping slices.
/// Where a buffer comes from.
///
/// Both methods take `&self`, not `&mut self`, and that is deliberate: a
/// `&mut` borrow of the whole arena is a promise to the optimizer that nothing
/// else reaches any of it for as long as the borrow lives, and the slices this
/// hands out outlive it. The fourth panel's buffers came back with a null
/// pointer and the right length until this changed - undefined behaviour
/// showing up as a wrong number, which is what undefined behaviour looks like.
/// With `&self` and a cursor behind a `Cell`, the only live paths into the run
/// are the slices themselves, and those never overlap.
// The trait itself is in the ABI now: the kernel's heap and the program's bump
// allocator both implement it, and the kernel implementing a trait defined by
// the desktop is the dependency pointing the wrong way.
pub use abi::arena::Arena;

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
    /// Four panels, named rather than in an array. An array of these was the
    /// one place a defect appeared: the fourth element came back through a
    /// destructuring pattern with a null pointer, while the array itself read
    /// soundly by index. See docs/desktop-port.md.
    pub rail: GlassBuffers,
    pub main_panel: GlassBuffers,
    pub right_panel: GlassBuffers,
    pub bar: GlassBuffers,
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
    arena: &A,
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

pub fn panel<A: Arena>(arena: &A, rect: Rect) -> Result<GlassBuffers, &'static str> {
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

pub fn buffers<A: Arena>(arena: &A) -> Result<Buffers, &'static str> {
    let short = "buffers: the heap ran out";
    let backplate = arena.words(SCREEN_WIDTH * SCREEN_HEIGHT).ok_or(short)?;
    // No full-screen compose canvas is carved here. The program builds its own
    // canvas surface over a fixed address and the compositor targets either
    // that or the screen, so this buffer was 3.91 MiB of the heap allocated at
    // every boot and read by nobody. One pixel keeps the field's shape without
    // the cost; the measurement that found it is in docs/desktop-port.md.
    let canvas = make_canvas(arena, 1, 1)?;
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
    let rail = panel(arena, RAIL_RECT)?;
    let main_panel = panel(arena, MAIN_RECT)?;
    let right_panel = panel(arena, RIGHT_RECT)?;
    let bar = panel(arena, BAR_RECT)?;
    Ok(Buffers {
        backplate,
        canvas,
        windows,
        rail,
        main_panel,
        right_panel,
        bar,
    })
}


// ---------------------------------------------------------------------------
// Building the things the desktop draws with: a panel's glass, a window's
// frame, and the frame a window shows while it is being dragged.

pub fn make_glass(rect: Rect, buffers: GlassBuffers, format: abi::surface::PixelFormat) -> Glass {
    Glass::new(format, buffers, rect)
}


/// Builds one window's frame: the frame under it, the glass, the shadow, and
/// the place it takes in the stack.
///
/// `behind` is the frame the window's glass samples. At boot that is the screen,
/// because the desktop has just been blitted to it; afterwards it is the
/// desktop's own canvas, because the screen at a window's rectangle is the
/// window, and a window that samples the screen samples itself.
pub fn build_window(
    index: usize,
    buffers: &mut WindowBuffers,
    desktop: &Desktop,
    behind: &Surface,
    format: abi::surface::PixelFormat,
    compositor: &mut Compositor,
    slot: usize,
    add: bool,
) -> Option<usize> {
    let rect = desktop.window_rect(index);
    let width = WINDOW_W[index];
    let height = WINDOW_H[index];
    // The shadow leaves this struct the first time the window is placed; the
    // compositor owns it from then on and rebuilds it whenever the window
    // moves. Taking it before the canvas is borrowed keeps the two borrows
    // apart.
    let shadow_buffer = if add { buffers.shadow.take() } else { None };
    let alpha_buffer = if add { buffers.shadow_alpha.take() } else { None };
    let surface = unsafe {
        Surface::from_buffer(
            buffers.canvas.words.as_mut_ptr(),
            width,
            height,
            format,
        )
    };
    // A window over a panel is glass on glass, which G6 forbids, so the
    // resolver answers with a raised fill and says why.
    let surroundings = kit::material::Surroundings {
        reduce_transparency: false,
        panels: &[MAIN_RECT],
        glass_count: 4,
        repetitive_in_column: 0,
        has_backdrop: true,
    };
    let budget = kit::material::Budget { last_two_ms: [0, 0] };
    let (realisation, reason) = kit::material::resolve(
        kit::material::Request::Glass,
        kit::material::Role::Window,
        rect,
        kit::material::State::Resting,
        budget,
        &surroundings,
    );
    let (elevation, whiten) = match realisation {
        kit::material::Realisation::SurfaceAbove { lift, whiten } => {
            (lift as f32 / 100.0, whiten as f32 / 100.0)
        }
        _ => (1.0, 0.0),
    };
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("window ")
            .push_u64(index as u64)
            .push_str(": ")
            .push_str(match reason {
                kit::material::Reason::GlassOnGlass => "GlassOnGlass",
                kit::material::Reason::AsRequested => "AsRequested",
                kit::material::Reason::NoBackdrop => "NoBackdrop",
                kit::material::Reason::ReduceTransparency => "ReduceTransparency",
                kit::material::Reason::TooSmall => "TooSmall",
                kit::material::Reason::OverCount => "OverCount",
                kit::material::Reason::FrameBudget => "FrameBudget",
                kit::material::Reason::RepetitiveContent => "RepetitiveContent",
                kit::material::Reason::NotASurface => "NotASurface",
            })
            .push_str(", a surface above the stack\n");
        // Where this line goes is the caller's business: the kernel prints it
        // to the serial port, a program has its own way of saying things.
        let _ = line;
    }
    // The backdrop the face derives from: the frame under this rect,
    // downsampled and blurred.
    let backdrop = unsafe {
        Surface::from_buffer(
            buffers.backdrop.as_mut_ptr(),
            WINDOW_SMALL_W[index],
            WINDOW_SMALL_H[index],
            format,
        )
    };
    compositor.window_backdrop(slot, behind, rect, &backdrop);
    // The band's backdrop: the sharp frame under the window, with the margin
    // the refraction reaches into. Its origin is the window's, so a sample at
    // the window's own coordinates lands where it should.
    let raw = unsafe {
        Surface::from_buffer(
            buffers.band.as_mut_ptr(),
            WINDOW_BAND_W[index],
            WINDOW_BAND_H[index],
            format,
        )
    };
    raw.copy_rect(
        Rect::new(
            0,
            0,
            WINDOW_BAND_W[index] as i32,
            WINDOW_BAND_H[index] as i32,
        ),
        behind,
        Rect::new(
            rect.x - WINDOW_MARGIN as i32,
            rect.y - WINDOW_MARGIN as i32,
            WINDOW_BAND_W[index] as i32,
            WINDOW_BAND_H[index] as i32,
        ),
    );
    // The band is the sharp frame, so the windows under this one have to be in
    // it as well: the bevel bends what is actually behind the edge.
    compositor.stamp_below(
        slot,
        &raw,
        (rect.x - WINDOW_MARGIN as i32, rect.y - WINDOW_MARGIN as i32),
    );
    let band = raw.with_origin(-(WINDOW_MARGIN as i32), -(WINDOW_MARGIN as i32));

    // What this window says about itself. The two differ only here.
    let mut size_text = gfx::fmt::Buf::new();
    size_text
        .push_u64(width as u64)
        .push_str(" x ")
        .push_u64(height as u64);
    let mut origin_text = gfx::fmt::Buf::new();
    origin_text
        .push_u64(rect.x as u64)
        .push_str(", ")
        .push_u64(rect.y as u64);
    let mut order_text = gfx::fmt::Buf::new();
    let position = desktop
        .window_order()
        .iter()
        .position(|&w| w == index)
        .unwrap_or(0);
    order_text
        .push_u64((position + 1) as u64)
        .push_str(" of ")
        .push_u64(WINDOW_COUNT as u64);
    let label = if index == 0 {
        desktop::WindowLabel {
            title: "Ghimd",
            subtitle: "a window, drawn into its own canvas",
            rows: [
                ("size", size_text.as_str()),
                ("origin", origin_text.as_str()),
                ("z-order", order_text.as_str()),
                ("canvas", "its own"),
            ],
        }
    } else {
        desktop::WindowLabel {
            title: "Lubb",
            subtitle: "the kernel under this desktop",
            rows: [
                ("version", "0.1.0-preview"),
                ("arch", "x86-64"),
                ("mode", "TCG, no KVM"),
                ("canvas", "its own"),
            ],
        }
    };

    desktop::paint_window(
        &surface,
        Rect::new(0, 0, width as i32, height as i32),
        WINDOW_RADIUS,
        &backdrop,
        (0, 0),
        elevation,
        whiten,
        desktop.window_lift(index),
        desktop.scene_light(),
        Some((&band, desktop.panel_tint(1))),
        &label,
    );

    if add {
        let (shadow_width, shadow_height) =
            glass_kit::shadow_size(width as i32, height as i32);
        let mut shadow = glass_kit::Shadow::new(
            shadow_buffer?,
            shadow_width,
            shadow_height,
            rect,
        )
        .with_alpha(alpha_buffer?);
        shadow.build(&gfx::shape::Shape::RoundedRect {
            rect,
            radius: WINDOW_RADIUS,
        });
        compositor.add_window(rect, surface, (rect.x, rect.y), WINDOW_RADIUS, shadow)
    } else {
        compositor.place_window(slot, rect, (rect.x, rect.y));
        Some(slot)
    }
}

/// One frame of window work: the stack follows the focus, and a window whose
/// glass is stale is built again.
pub fn window_frame(
    windows: &mut [WindowBuffers; WINDOW_COUNT],
    desktop: &mut Desktop,
    compositor: &mut Compositor,
    slots: &mut [usize; WINDOW_COUNT],
    last_rects: &mut [Rect; WINDOW_COUNT],
    damage: &mut Damage,
    format: abi::surface::PixelFormat,
) {
    // The stack follows the focus: the focused window is the top one, and
    // everything that was above it comes down a place.
    for index in 0..WINDOW_COUNT {
        if desktop.window_focused(index) && slots[index] != WINDOW_COUNT {
            let old = slots[index];
            let now = compositor.raise(old);
            desktop::follow_raise(slots, index, old, now);
            // What is above what changed, so every window is painted again.
            for other in 0..WINDOW_COUNT {
                damage.add(
                    desktop
                        .window_rect(other)
                        .inset(-desktop::WINDOW_SHADOW_REACH),
                );
            }
        }
    }

    for index in 0..WINDOW_COUNT {
        let rect = desktop.window_rect(index);
        if desktop.window_repaint_due(index) {
            let behind = compositor.desktop_canvas();
            build_window(
                index,
                &mut windows[index],
                desktop,
                &behind,
                format,
                compositor,
                slots[index],
                false,
            );
            desktop.window_repainted(index);
            damage.add(rect.inset(-desktop::WINDOW_SHADOW_REACH));
            last_rects[index] = rect;
        } else if rect != last_rects[index] {
            // A window that is being dragged moves without its glass being
            // rebuilt: the refraction settles when the pointer lets go.
            compositor.place_window(slots[index], rect, (rect.x, rect.y));
            last_rects[index] = rect;
        }
    }
}
