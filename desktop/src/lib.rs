//! The desktop: four zones, one grid, and the state that makes them move.
//!
//! The layout is fixed and it is the whole screen: a narrow rail on the left
//! that selects what the main panel shows, a dominant main panel, a narrower
//! panel on the right that reports what the machine is doing, and a command
//! bar across the bottom. Every gap between them is a step on the same spacing
//! scale, so the screen is one grid rather than four boxes that happen to be
//! near each other.
//!
//! The desktop owns the state (which view is showing, what the pointer is over,
//! what has been typed) and paints it. It does not own the pixels: the
//! compositor does, and it asks the desktop to draw a damaged region, which is
//! why every paint function here takes a clip.
//!
//! Everything it knows about the machine it knows through the services, so the
//! same file runs in the kernel and in the gallery.

#![no_std]

pub mod compositor;

/// What the second window shows: a card, and a line of text on it.
///
/// Painted in the canvas's own coordinates, origin at the window's top-left.
/// That is the whole point of a window owning a canvas: nothing in here knows
/// or cares where the window sits on the screen, and moving it costs nothing
/// but a different rectangle in the compositor.
/// How far inside the edge the rim reaches, in pixels.
const RIM_WIDTH: i64 = 3;
/// The one corner in the system: the window's radius, which every other
/// surface takes. One material, one shape.
const WINDOW_CORNER: i32 = 26;
/// The face's falloff toward its own edges, shared by every surface: how far in
/// it starts, and how many levels it has lost at the very edge.
const FACE_FALLOFF: i32 = 34;
const FACE_FALLOFF_DEPTH: u8 = 14;

pub fn paint_window(
    surface: &Surface,
    card: Rect,
    radius: i32,
    behind: &Surface,
    at: (i32, i32),
    elevation: f32,
    whiten: f32,
    // How far this window's rim stands above its face. Focus is this number.
    lift: f32,
    light: (f32, f32),
    band: Option<(&Surface, Color)>,
    label: &WindowLabel,
) {
    let clip = surface.bounds();
    let shape = Shape::RoundedRect { rect: card, radius };
    // The face is derived from what is behind the window, the way a panel's is
    // derived from what is behind a panel: sample the backdrop under this
    // pixel, run it through the same face, and lift the result. A window with a
    // fixed value is a card laid on a picture; a window whose face moves with
    // the scene is a pane of something.
    let face = Face::for_short_side(card.w.min(card.h));
    // `behind` may be the size of the card or smaller - the window's backdrop
    // is kept at a quarter scale and blurred - so the sample is bilinear in the
    // backdrop's own pixels. A surface the size of the card lands on whole
    // pixels and this costs nothing there.
    let bw = behind.width.max(1) as i32;
    let bh = behind.height.max(1) as i32;
    shape.fill_with(clip, |x, y, coverage| {
        let u = (x - card.x - at.0) * bw * 256 / card.w.max(1);
        let v = (y - card.y - at.1) * bh * 256 / card.h.max(1);
        let (x0, fx) = ((u >> 8).clamp(0, bw - 1), (u & 255) as u32);
        let (y0, fy) = ((v >> 8).clamp(0, bh - 1), (v & 255) as u32);
        let x1 = (x0 + 1).min(bw - 1);
        let y1 = (y0 + 1).min(bh - 1);
        let at_px = |px: i32, py: i32| behind.read(behind.origin_x + px, behind.origin_y + py);
        let (a, b, c, d) = (at_px(x0, y0), at_px(x1, y0), at_px(x0, y1), at_px(x1, y1));
        let mix = |p: u8, q: u8, r: u8, s: u8| -> u8 {
            let top = p as u32 * (256 - fx) + q as u32 * fx;
            let bottom = r as u32 * (256 - fx) + s as u32 * fx;
            ((top * (256 - fy) + bottom * fy) >> 16) as u8
        };
        let sample = Color::rgba(mix(a.r, b.r, c.r, d.r), mix(a.g, b.g, c.g, d.g), mix(a.b, b.b, c.b, d.b), 255);
        let mut derived = face.apply(sample);
        // The same falloff a panel's face has: a pane's light path lengthens at
        // its border, so its face is not one value across it. A window without
        // this was a sheet of one colour laid on a panel that is not.
        let edge = (x - card.x)
            .min(y - card.y)
            .min(card.right() - x)
            .min(card.bottom() - y)
            .max(0);
        if edge < FACE_FALLOFF {
            let t = (FACE_FALLOFF - edge) as u32;
            // The rim's own pixels are not fallen off, for the same reason the
            // panels' are not: the rim lifts the face, and a face already down
            // fourteen levels has nothing to lift.
            let enter = (edge - gfx::shape::Shape::RIM_WIDTH as i32 + 1).max(0) as u32;
            let amount = (t * t * FACE_FALLOFF_DEPTH as u32 * enter.min(4)
                / (FACE_FALLOFF as u32 * FACE_FALLOFF as u32 * 4)) as u8;
            // A darkening of the colour, not a reduction of its alpha: this
            // pixel is opaque, and the alpha below is overwritten with the
            // lift's own. The first version scaled the alpha and did nothing at
            // all - traced on the running build, the face read 93,14,0 before
            // the falloff and 93,14,0 after it.
            let darken = |v: u8| (v as u32 * (255 - amount as u32) / 255) as u8;
            derived = Color::rgba(darken(derived.r), darken(derived.g), darken(derived.b), 255);
        }
        // Elevation multiplies rather than painting white over the face: more
        // light on the same surface keeps the hue, and a warm face stays warm
        // as it rises.
        let lift = |v: u8| ((v as f32 * elevation).min(255.0)) as u8;
        let (raised_r, raised_g, raised_b) = (lift(derived.r), lift(derived.g), lift(derived.b));
        // Light landing on a translucent surface carries the white of the scene
        // with it, so a lifted face mixes a little toward its own white point.
        // Without this the face is a saturated slab of the colour behind it;
        // with it, it reads as lit.
        let white = raised_r.max(raised_g).max(raised_b) as f32;
        let whiten_px = |v: u8| (v as f32 + (white - v as f32) * whiten).min(255.0) as u8;
        let lifted = Color::rgba(
            whiten_px(raised_r),
            whiten_px(raised_g),
            whiten_px(raised_b),
            255,
        );
        surface.blend(x, y, lifted.scaled_alpha(coverage, shape_mod::SAMPLES));
    });
    // The rim is the panels' rim: the same function, the same ramp, the same
    // colour rule, multiplied by the same coverage. A window and a panel differ
    // in elevation and size and in nothing else.

    // The bevel band, from the sharp backdrop at full resolution with its
    // margin: the same call, the same width, the same outward displacement and
    // the same falloff the panels use. A window and a panel are the same object
    // at different heights, and this was the last thing that made them not.
    if let Some((backdrop, tint)) = band {
        glass::refraction::paint(
            surface,
            backdrop,
            &shape,
            tint,
            &glass::refraction::Bevel::DEFAULT,
            clip,
        );
    }
    shape.rim(surface, light, lift, clip);
    let inset = layout::PANEL_PADDING;
    // Secondary text is a function of the face, not a constant. A fixed grey
    // chosen against a dark face was measured at 2.19 to 1 against the lifted
    // one - below any readable ratio - because the face rose and the grey did
    // not. So the mix toward white is the smallest that reaches 4.5 to 1 on
    // this face, whatever the face turns out to be.
    let face_here = surface.read(card.x + inset, card.y + inset + 2);
    let secondary = {
        let luma = |c: Color| {
            0.2126 * c.r as f32 + 0.7152 * c.g as f32 + 0.0722 * c.b as f32
        };
        let contrast = |a: Color, b: Color| {
            let (x, y) = (luma(a) / 255.0, luma(b) / 255.0);
            let (hi, lo) = if x > y { (x, y) } else { (y, x) };
            (hi + 0.05) / (lo + 0.05)
        };
        let mix = |t: f32| {
            let channel = |v: u8| (v as f32 + (255.0 - v as f32) * t) as u8;
            Color::rgba(
                channel(face_here.r),
                channel(face_here.g),
                channel(face_here.b),
                255,
            )
        };
        let mut chosen = mix(1.0);
        for step in 1..=20 {
            let candidate = mix(step as f32 / 20.0);
            if contrast(candidate, face_here) >= 4.5 {
                chosen = candidate;
                break;
            }
        }
        chosen
    };
    text::draw(
        surface,
        card.x + inset,
        card.y + inset + typography::DISPLAY.ascent(),
        label.title,
        typography::DISPLAY,
        color::TEXT_PRIMARY,
        clip,
    );
    text::draw(
        surface,
        card.x + inset,
        card.y + inset + typography::DISPLAY.line_height() + space::XS + typography::CAPTION.ascent(),
        label.subtitle,
        typography::CAPTION,
        secondary,
        clip,
    );

    // The window's body: its own geometry, which is content that belongs in a
    // window and is true. An empty pane reads as a card; a pane with the facts
    // of its own existence in it reads as a window.
    let mut y = card.y
        + inset
        + typography::DISPLAY.line_height()
        + space::XS
        + typography::CAPTION.line_height()
        + space::XL;
    for (name, value) in label.rows {
        text::draw(
            surface,
            card.x + inset,
            y + typography::MICRO.ascent(),
            name,
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );
        text::draw_right(
            surface,
            card.right() - inset,
            y + typography::NUMERIC.ascent(),
            value,
            typography::NUMERIC,
            secondary,
            clip,
        );
        y += typography::NUMERIC.line_height() + space::SM;
    }
}

use kit::Draw;
use kit::text::FaceOf;
use kit::blend::Blend;
use kit::blend::Color;
use kit::component::{
    blend, Button, Card, Field, ListRow, RailItem, Slider, State, Toggle, WindowFrame,
};
use kit::backdrop::Scene;
use crate::compositor::Damage;
use kit::fmt::Buf;
use kit::glass::{Face, Glass};
use kit::icons::Icon;
use kit::motion::{Animated, Curve, Spring};
use kit::service::{
    ClockService, DisplayInfo, DisplayService, Entry, InputService, Key, Modifiers, Pointer,
    PowerService, StorageService, WallClock,
};
use kit::shape::{self as shape_mod, Shape};
use kit::surface::{Rect, Surface};
use kit::text::{self, Style};
use kit::theme::Theme;
use kit::tokens::{
    color, layout, motion as timing, radius, space, stroke, typography,
};

/// How many windows the desktop can hold at once. Fixed, like the panel count:
/// a window's canvas is claimed from the heap at build time, so the number of
/// windows is a build decision until a program can ask for one.
pub const WINDOW_COUNT: usize = 2;

/// Where each window starts, and how big it is. A window's size is fixed - its
/// canvas is - and its position is not: this is the rectangle it is born at,
/// and the pointer is what moves it after that.
pub const WINDOW_START: [Rect; WINDOW_COUNT] = [
    Rect::new(430, 300, 420, 280),
    Rect::new(560, 430, 380, 240),
];

/// How far a window's shadow reaches past its own rectangle, so damage that
/// erases a window also erases the shadow it left behind. The shadow's surface
/// is the window inset by the spread, and this is that spread plus the
/// quarter-scale rounding.
pub const WINDOW_SHADOW_REACH: i32 = 44;

/// How far the focused window's rim stands above its face, and how far an
/// unfocused one's does. Same expression, same light, a smaller amount: focus
/// is a step in the same language, not a different treatment.
pub const RIM_LIFT_FOCUSED: f32 = 21.0;
pub const RIM_LIFT_UNFOCUSED: f32 = 9.0;

/// One window on the desktop: where it is, and whether its glass has to be
/// rebuilt.
#[derive(Clone, Copy)]
pub struct WindowState {
    pub rect: Rect,
    /// The backdrop under it changed, or its focus did, so the glass is stale.
    pub repaint: bool,
    /// It is being dragged: the glass waits until the pointer lets go, because
    /// a window that rebuilds its refraction every frame of a drag is a window
    /// that drags at the speed of the blur.
    pub moving: bool,
}

/// A drag in progress: which window, and where inside it the pointer took
/// hold, so the window keeps that grip instead of jumping its corner to the
/// pointer.
#[derive(Clone, Copy)]
struct Drag {
    window: usize,
    grab: (i32, i32),
}

/// The pixels a window changes by moving from `before` to `after`: the bands it
/// left behind and the bands it entered, with the shadow that moved with them.
/// The rectangle the two positions share does not change - a window's pixels
/// are its own and its glass is frozen while it moves - so it is not damaged.
///
/// Four rectangles, never overlapping: the damage list merges overlapping ones
/// into their bounding box, and a bounding box here is the whole window, which
/// is what this is trying to avoid. The two side bands take the full height;
/// the top and bottom bands take only the columns the two positions share.
pub fn moved_strips(before: Rect, after: Rect) -> [Rect; 4] {
    let reach = WINDOW_SHADOW_REACH;
    let union = before.union(after);
    let outer = union.inset(-reach);
    let shared = before.intersect(after);
    let mut strips = [Rect::NOTHING; 4];
    if shared.is_empty() {
        // No overlap at all: the whole of both positions changed.
        strips[0] = outer;
        return strips;
    }
    strips[0] = Rect::new(outer.x, outer.y, shared.x - outer.x, outer.h);
    strips[1] = Rect::new(
        shared.right(),
        outer.y,
        outer.right() - shared.right(),
        outer.h,
    );
    strips[2] = Rect::new(shared.x, outer.y, shared.w, shared.y - outer.y);
    strips[3] = Rect::new(
        shared.x,
        shared.bottom(),
        shared.w,
        outer.bottom() - shared.bottom(),
    );
    strips
}

/// Moves a window to the top of the stack, everything above it down one place.
///
/// The stack is a list and raising is a rotation, which is the whole of the
/// z-order in this desktop: there is no other way for a window to change place.
pub fn raise_to_top(order: &mut [usize; WINDOW_COUNT], index: usize) {
    let Some(position) = order.iter().position(|&w| w == index) else {
        return;
    };
    for i in position..WINDOW_COUNT - 1 {
        order[i] = order[i + 1];
    }
    order[WINDOW_COUNT - 1] = index;
}

/// What a window says about itself. The two windows differ only here: a title
/// is content, and content belongs to the window rather than to the glass it
/// is drawn on.
pub struct WindowLabel<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub rows: [(&'a str, &'a str); 4],
}

pub const PANEL_COUNT: usize = 4;
pub const RAIL_PANEL: usize = 0;
pub const MAIN_PANEL: usize = 1;
pub const RIGHT_PANEL: usize = 2;
pub const BAR_PANEL: usize = 3;

/// The four zones, computed from the screen. The design is 1280x800; a larger
/// screen gets the same desktop centred in it, because the panel caches are
/// sized for the design and a desktop that changes size between machines is a
/// phase-2 problem.
pub struct Layout {
    pub screen: Rect,
    pub rail: Rect,
    pub main: Rect,
    pub right: Rect,
    pub bar: Rect,
}

/// The four zones at the design size, with the bleed that makes a surface meet
/// a screen edge flush. One source: `for_screen` offsets these and the kernel
/// sizes its buffers from them, so the two cannot drift - they disagreed once
/// and the panel buffers overran, which is a panic at boot rather than a visual
/// defect.
pub const DESIGN_RAIL: Rect = Rect::new(24, 24, 72, 680);
pub const DESIGN_MAIN: Rect = Rect::new(112, 24, 828, 680);
pub const DESIGN_RIGHT: Rect = Rect::new(956, 24, 300, 680);
pub const DESIGN_BAR: Rect = Rect::new(24, 720, 1232, 56);

impl Layout {
    pub const DESIGN_WIDTH: i32 = 1280;
    pub const DESIGN_HEIGHT: i32 = 800;

    pub fn for_screen(width: i32, height: i32) -> Self {
        let design_width = width.min(Self::DESIGN_WIDTH);
        let design_height = height.min(Self::DESIGN_HEIGHT);
        let offset_x = (width - design_width) / 2;
        let offset_y = (height - design_height) / 2;

        // No dead margin, and no cropped corner. A surface that meets the
        // screen's edge runs past it by the corner radius, so the corners the
        // screen cuts off are the ones that would have been rounded and the
        // surface reads as flush rather than as a panel someone cropped. What
        // is left visible is square at the edge and rounded toward the inside.
        let place = |design: Rect| {
            Rect::new(
                offset_x + design.x,
                offset_y + design.y,
                design.w,
                design.h,
            )
        };
        let rail = place(DESIGN_RAIL);
        let main = place(DESIGN_MAIN);
        let right = place(DESIGN_RIGHT);
        let bar = place(DESIGN_BAR);

        Self {
            screen: Rect::new(offset_x, offset_y, design_width, design_height),
            rail,
            main,
            right,
            bar,
        }
    }

    pub fn panels(&self) -> [Rect; PANEL_COUNT] {
        [self.rail, self.main, self.right, self.bar]
    }
}

/// What the main panel is showing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Overview,
    System,
    Input,
    Settings,
}

impl View {
    pub const ALL: [View; 4] = [View::Overview, View::System, View::Input, View::Settings];

    pub fn label(self) -> &'static str {
        match self {
            View::Overview => "Overview",
            View::System => "System",
            View::Input => "Input",
            View::Settings => "Settings",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            View::Overview => "what this machine is doing",
            View::System => "measured, not estimated",
            View::Input => "live, from the controller",
            View::Settings => "and the one thing that changes them",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            View::Overview => Icon::Overview,
            View::System => Icon::Performance,
            View::Input => Icon::Input,
            View::Settings => Icon::Settings,
        }
    }
}

/// What the pointer is over.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Rail(usize),
    /// A window, by its own index. A window is above the desktop, so it is
    /// tested before anything that lives on the desktop.
    Window(usize),
    /// One of the service rows under the cards.
    Row(usize),
    Toggle,
    Slider,
    Field,
    Power,
    None,
}

/// The numbers the frame loop measured, as the right panel prints them.
#[derive(Clone, Copy)]
pub struct FrameStats {
    pub frame_ms: f32,
    /// What the last glass rebuild cost, in milliseconds. A rebuild happens
    /// when the backdrop or the layout changes, not every frame, so this is
    /// usually the last one rather than the current one - and once the scene
    /// invalidates every frame it becomes the number the frame is made of.
    pub glass_ms: f32,
    pub interval_ms: f32,
    pub damaged: usize,
    pub damage_area: i64,
    pub frames: u64,
    pub boot_ms: Option<u64>,
    pub firmware_ms: Option<u64>,
    pub bootloader_ms: Option<u64>,
    pub kernel_ms: Option<u64>,
    /// Pages the frame allocator holds, from the memory map the bootloader
    /// handed over: free, handed out, and reserved inside the usable regions.
    pub memory_free: u64,
    pub memory_used: u64,
    pub memory_reserved: u64,
    /// Timer interrupts taken since boot: a stalled timer is a number that
    /// stops moving.
    pub ticks: u64,
    /// Every interrupt taken, of any kind.
    pub interrupts: u64,
    history: [f32; 48],
    history_len: usize,
    history_head: usize,
}

impl FrameStats {
    pub const fn new() -> Self {
        Self {
            frame_ms: 0.0,
            glass_ms: 0.0,
            interval_ms: 0.0,
            damaged: 0,
            damage_area: 0,
            frames: 0,
            boot_ms: None,
            firmware_ms: None,
            bootloader_ms: None,
            kernel_ms: None,
            memory_free: 0,
            memory_used: 0,
            memory_reserved: 0,
            ticks: 0,
            interrupts: 0,
            history: [0.0; 48],
            history_len: 0,
            history_head: 0,
        }
    }

    pub fn push(&mut self, frame_ms: f32) {
        self.history[self.history_head] = frame_ms;
        self.history_head = (self.history_head + 1) % self.history.len();
        if self.history_len < self.history.len() {
            self.history_len += 1;
        }
    }

    /// The samples, oldest first.
    pub fn sample(&self, index: usize) -> f32 {
        if index >= self.history_len {
            return 0.0;
        }
        let start = (self.history_head + self.history.len() - self.history_len) % self.history.len();
        self.history[(start + index) % self.history.len()]
    }
}

/// The command bar's text: a fixed buffer, because there is nowhere to
/// allocate.
pub struct TextInput {
    bytes: [u8; 48],
    len: usize,
}

impl TextInput {
    pub const fn new() -> Self {
        Self {
            bytes: [0; 48],
            len: 0,
        }
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn push(&mut self, character: char) {
        let mut buffer = [0u8; 4];
        let encoded = character.encode_utf8(&mut buffer).as_bytes();
        for byte in encoded {
            if self.len < self.bytes.len() {
                self.bytes[self.len] = *byte;
                self.len += 1;
            }
        }
    }

    pub fn backspace(&mut self) {
        if self.len == 0 {
            return;
        }
        // Step back over a whole UTF-8 character, not one byte.
        self.len -= 1;
        while self.len > 0 && (self.bytes[self.len] & 0xc0) == 0x80 {
            self.len -= 1;
        }
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }
}

/// The sheen: a highlight that follows the pointer across the glass, plus a
/// second, slower one that keeps the surface alive when nothing is touched.
/// Both are drawn as an overlay, after the cached panels, so light on the glass
/// never costs a content repaint. The radius is the whole cost: the disc is
/// what gets repainted, and it is repainted from the canvas.
/// The service rows in the overview: one per service the desktop shows.
const SERVICE_ROWS: usize = 4;
const SHEEN_RADIUS: i32 = 160;
/// How much of the remaining distance the sheen closes each frame. A fraction
/// rather than a step, so it settles instead of arriving.
const SHEEN_FOLLOW: f32 = 0.18;
/// The slow source's period in milliseconds, and how far it wanders. It stays
/// well inside the pointer's disc, so one damaged disc covers both.
const SHEEN_DRIFT_MS: u64 = 24_000;
const SHEEN_DRIFT_X: i32 = 60;
const SHEEN_DRIFT_Y: i32 = 30;
/// Peak alpha of each source, out of 255. Both are low: a sheen that reads as
/// a spot of white is a spot of white, not light.
const SHEEN_POINTER_PEAK: u8 = 0x12;
const SHEEN_DRIFT_PEAK: u8 = 0x0a;

/// The disc's falloff, pre-rendered: one byte of alpha for every squared
/// distance from the centre, for each of the two sources. The gradient has the
/// same shape in every frame, so computing it per pixel (a multiply, a divide
/// and two more multiplies for each source, on every pixel of a 320-pixel
/// disc) is work the frame repeats for nothing. It is computed once here, and
/// painting a pixel costs two lookups.
const SHEEN_R2: u32 = (SHEEN_RADIUS * SHEEN_RADIUS) as u32;
const SHEEN_TABLE_LEN: usize = (SHEEN_R2 + 1) as usize;

const fn sheen_falloff(peak: u8) -> [u8; SHEEN_TABLE_LEN] {
    let mut table = [0u8; SHEEN_TABLE_LEN];
    let mut d2 = 0u32;
    while d2 < SHEEN_R2 {
        let fall = 255 - d2 * 255 / SHEEN_R2;
        table[d2 as usize] = (peak as u32 * fall * fall / 255 / 255) as u8;
        d2 += 1;
    }
    table
}

static SHEEN_POINTER: [u8; SHEEN_TABLE_LEN] = sheen_falloff(SHEEN_POINTER_PEAK);
static SHEEN_DRIFT: [u8; SHEEN_TABLE_LEN] = sheen_falloff(SHEEN_DRIFT_PEAK);

pub struct Desktop {
    pub layout: Layout,
    /// The theme this desktop draws with. Every visual value comes from here,
    /// so a second desktop, or a theme file, changes the look without touching
    /// a component.
    pub theme: Theme,
    pub glass: [Glass; PANEL_COUNT],
    pub stats: FrameStats,

    view: View,
    hover: Hit,
    pressed: Hit,

    /// The windows on the desktop, by their own index, and the order they are
    /// stacked in, bottom first. A window's index is its identity and never
    /// changes; its place in the stack does, which is what raising is.
    windows: [WindowState; WINDOW_COUNT],
    order: [usize; WINDOW_COUNT],
    focused: usize,
    drag: Option<Drag>,

    /// The rail's selection indicator, in pixels down the rail.
    indicator: Spring,
    /// How much each rail item is hovered, eased.
    hover_amounts: [Animated; 4],
    /// The same for the service rows, which are the things in the main panel a
    /// pointer can land on.
    row_hover: [Animated; 4],
    /// Which row of the service list is the current one. A row is selected by
    /// being the thing the panel is about, not by the pointer.
    selected_row: usize,
    /// What each of those was last painted at. A fade that has finished still
    /// has one frame left to paint, and a fade that settles between two frames
    /// damages nothing: without this the row keeps the value from the last
    /// frame that happened to fall inside the animation, which is a highlight
    /// that never goes away.
    hover_painted: [f32; 8],
    /// The same guard for the two animations that are not hover: the field's
    /// focus and the content arriving after a view change. Both end on a value
    /// worth painting, and neither used to be painted at the end.
    focus_painted: f32,
    arrival_painted: f32,
    /// How focused the command bar is, eased.
    field_focus: Animated,
    /// How far the panel content has come in after a view change.
    content_arrival: Animated,

    field: TextInput,
    field_focused: bool,
    notice: Buf,
    notice_until: u64,

    grid: bool,
    tint: u8,
    /// Whether the caret is in its visible half of the blink, so a change is
    /// one overlay repaint of the caret and not a repaint of the field.
    caret_on: bool,
    /// Where the pointer-driven sheen is, in screen pixels. It lags the
    /// pointer: a highlight that snaps reads as a cursor.
    sheen_x: f32,
    sheen_y: f32,

    wall: Option<WallClock>,
    clock_source: &'static str,
    display: DisplayInfo,
    input_description: &'static str,
    storage_label: &'static str,
    entries: &'static [Entry],
    pointer: Pointer,
    modifiers: Modifiers,
    last_key: char,
    keys_seen: u64,
    now: u64,
    started: u64,
}

impl Desktop {
    pub fn new(layout: Layout, glass: [Glass; PANEL_COUNT], started: u64) -> Self {
        let sheen_x = layout.main.x as f32 + layout.main.w as f32 * 0.5;
        let sheen_y = layout.main.y as f32 + layout.main.h as f32 * 0.5;
        let mut desktop = Self {
            layout,
            theme: Theme::DEFAULT,
            glass,
            stats: FrameStats::new(),
            view: View::Overview,
            hover: Hit::None,
            pressed: Hit::None,
            windows: [
                WindowState {
                    rect: WINDOW_START[0],
                    // Built at boot, from the frame the desktop is composited
                    // into before the windows go on it.
                    repaint: false,
                    moving: false,
                },
                WindowState {
                    rect: WINDOW_START[1],
                    repaint: false,
                    moving: false,
                },
            ],
            // The first window starts on top and focused, so the desktop comes
            // up with something to look at rather than two equal panes.
            order: [1, 0],
            focused: 0,
            drag: None,
            indicator: Spring::new(0.0, 0.0),
            hover_amounts: [Animated::new(0.0); 4],
            row_hover: [Animated::new(0.0); 4],
            selected_row: 3,
            hover_painted: [0.0; 8],
            focus_painted: 0.0,
            arrival_painted: 1.0,
            field_focus: Animated::new(0.0),
            content_arrival: Animated::new(1.0),
            field: TextInput::new(),
            field_focused: false,
            notice: Buf::new(),
            notice_until: 0,
            grid: false,
            tint: kit::tokens::color::PANEL_TINT.a,
            caret_on: true,
            sheen_x,
            sheen_y,
            wall: None,
            clock_source: "none",
            display: DisplayInfo {
                width: 0,
                height: 0,
                bits_per_pixel: 0,
                firmware: "unknown",
            },
            input_description: "none",
            storage_label: "none",
            entries: &[],
            pointer: Pointer {
                x: 0,
                y: 0,
                buttons: 0,
            },
            modifiers: Modifiers::NONE,
            last_key: ' ',
            keys_seen: 0,
            now: started,
            started,
        };
        desktop.indicator.position = desktop.rail_item_rect(0).y as f32 + 12.0;
        desktop.indicator.target = desktop.indicator.position;
        desktop
    }

    // -----------------------------------------------------------------------
    // Geometry. Every rectangle the desktop uses is computed here, so painting
    // and hit-testing can never disagree about where something is.
    // -----------------------------------------------------------------------

    /// One material means one corner. A panel takes the window's own shape and
    /// the window's own radius, capped at half the short side so the bar does
    /// not become a pill; a panel that looked squarer than the window it sits
    /// under is the reason this exists.
    pub fn panel_shape(&self, panel: usize) -> Shape<'static> {
        let rect = self.layout.panels()[panel];
        let radius = WINDOW_CORNER.min(rect.w.min(rect.h) / 2);
        Shape::RoundedRect { rect, radius }
    }

    pub fn panel_tint(&self, panel: usize) -> Color {
        let base = match panel {
            RAIL_PANEL => color::RAIL_TINT,
            BAR_PANEL => color::BAR_TINT,
            _ => color::PANEL_TINT,
        };
        let tint = self.tint as u32 * 255 / 255;
        base.with_alpha((base.a as u32 * (128 + tint / 2) / 255) as u8)
    }

    pub fn rail_item_rect(&self, index: usize) -> Rect {
        let rail = self.layout.rail;
        let size = layout::RAIL_ITEM;
        // Two groups, with a step between them larger than the step inside
        // one: four icons evenly stacked read as a toolbar, and the eye needs
        // to see that the first two are one kind of thing and the last two
        // another.
        let group_gap = if index >= 2 { space::XL } else { 0 };
        Rect::new(
            rail.x + (rail.w - size) / 2,
            rail.y + space::MD + index as i32 * (size + space::SM) + group_gap,
            size,
            size,
        )
    }

    pub fn power_rect(&self) -> Rect {
        let rail = self.layout.rail;
        let size = layout::RAIL_ITEM;
        Rect::new(
            rail.x + (rail.w - size) / 2,
            rail.bottom() - space::MD - size,
            size,
            size,
        )
    }

    pub fn field_rect(&self) -> Rect {
        let bar = self.layout.bar;
        Rect::new(
            bar.x + space::LG,
            bar.y + (bar.h - Field::HEIGHT) / 2,
            (bar.w / 2).max(320),
            Field::HEIGHT,
        )
    }

    pub fn window_frame(&self) -> WindowFrame<'static> {
        WindowFrame {
            title: self.view.label(),
            detail: self.view.subtitle(),
        }
    }

    /// The three cards at the top of the overview.
    /// One of the service rows: the things in the main panel that answer to a
    /// pointer. They sit under the cards, one row each.
    fn row_rect(&self, index: usize) -> Rect {
        let content = self.window_frame().content_rect(self.layout.main);
        // The gap between sections is the larger end of the scale; the gaps
        // inside one are the smaller end. That contrast is what gives the panel
        // a beat - the window's air is the space after its title, not a bigger
        // inset.
        let top = self.card_rect(0).bottom() + space::XL;
        Rect::new(
            content.x,
            top + index as i32 * ListRow::HEIGHT,
            content.w,
            ListRow::HEIGHT,
        )
    }

    /// Where the first section starts: under the header block, one large step
    /// below it. The header's own height comes from the type, so the step is
    /// the only number here.
    fn section_top(content: Rect) -> i32 {
        let header = typography::HEADING.line_height()
            + space::XS
            + typography::CAPTION.line_height();
        content.y + header + space::XL
    }

    fn card_rect(&self, index: usize) -> Rect {
        let content = self.window_frame().content_rect(self.layout.main);
        let gap = space::LG;
        let width = (content.w - 2 * gap) / 3;
        Rect::new(
            content.x + index as i32 * (width + gap),
            Self::section_top(content),
            width,
            88,
        )
    }

    fn settings_toggle_rect(&self) -> Rect {
        let content = self.window_frame().content_rect(self.layout.main);
        Rect::new(
            content.right() - Toggle::WIDTH - space::XS,
            content.y + 8,
            Toggle::WIDTH,
            Toggle::HEIGHT,
        )
    }

    fn settings_slider_rect(&self) -> Rect {
        let content = self.window_frame().content_rect(self.layout.main);
        Rect::new(
            content.x,
            content.y + 76,
            content.w - 2 * space::XS,
            Slider::HEIGHT,
        )
    }

    fn settings_button_rect(&self) -> Rect {
        let content = self.window_frame().content_rect(self.layout.main);
        let button = Button::secondary("Power off");
        Rect::new(
            content.x,
            content.y + 132,
            button.width(),
            Button::HEIGHT,
        )
    }

    pub fn hit_test(&self, x: i32, y: i32) -> Hit {
        // The windows are above the desktop, so they are tested first, and
        // from the top of the stack down: the window on top is the one the
        // pointer lands on.
        for position in (0..WINDOW_COUNT).rev() {
            let index = self.order[position];
            if self.windows[index].rect.contains_point(x, y) {
                return Hit::Window(index);
            }
        }
        for index in 0..View::ALL.len() {
            if self.rail_item_rect(index).contains_point(x, y) {
                return Hit::Rail(index);
            }
        }
        if self.view == View::Overview {
            for index in 0..SERVICE_ROWS {
                if self.row_rect(index).contains_point(x, y) {
                    return Hit::Row(index);
                }
            }
        }
        if self.power_rect().contains_point(x, y) {
            return Hit::Power;
        }
        if self.field_rect().contains_point(x, y) {
            return Hit::Field;
        }
        if self.view == View::Settings {
            if self.settings_toggle_rect().contains_point(x, y) {
                return Hit::Toggle;
            }
            let slider = self.settings_slider_rect();
            if slider.inset(-space::SM).contains_point(x, y) {
                return Hit::Slider;
            }
        }
        Hit::None
    }

    // -----------------------------------------------------------------------
    // Update: services in, damage out.
    // -----------------------------------------------------------------------

    pub fn update(
        &mut self,
        input: &mut dyn InputService,
        clock: &dyn ClockService,
        storage: &dyn StorageService,
        display: &dyn DisplayService,
        power: &mut dyn PowerService,
        damage: &mut Damage,
    ) {
        self.now = clock.millis();
        self.wall = clock.wall();
        // What the panels say about the machine has to follow the machine: if
        // a line of it changes, the panel that shows it is damaged, or the
        // screen keeps the value from whenever it was last painted.
        let was = (
            self.input_description,
            self.clock_source,
            self.storage_label,
            self.display.firmware,
        );
        self.clock_source = clock.source();
        self.display = display.info();
        self.input_description = input.describe();
        self.storage_label = storage.label();
        self.entries = storage.entries();
        let now = (
            self.input_description,
            self.clock_source,
            self.storage_label,
            self.display.firmware,
        );
        if now != was {
            damage.add(self.layout.main);
            damage.add(self.layout.right);
        }

        let mut events = kit::service::Events::new();
        input.poll(&mut events);
        self.pointer = input.pointer();

        // The sheen lags the pointer by a fraction of the gap each frame. What
        // it leaves behind and what it arrives at are both overlay damage: the
        // pixels underneath did not change, so the compositor repaints them
        // from the canvas and never asks the content to draw again.
        let step_x = (self.pointer.x as f32 - self.sheen_x) * SHEEN_FOLLOW;
        let step_y = (self.pointer.y as f32 - self.sheen_y) * SHEEN_FOLLOW;
        let step = step_x * step_x + step_y * step_y;
        if step > 0.25 {
            let before = self.sheen_bounds();
            self.sheen_x += step_x;
            self.sheen_y += step_y;
            let after = self.sheen_bounds();
            // A step of a few pixels moves the gradient inside the disc by a
            // level or two, which is under the sheen's own eighteen: the bands
            // cover the edge and the interior can stand. A step past four
            // pixels moves it by more than that in the part the two discs
            // share, so the whole disc is repainted.
            if step > 16.0 {
                damage.add_overlay(before);
                damage.add_overlay(after);
            } else {
                for band in Self::crescent_bands(before, after) {
                    damage.add_overlay(band);
                }
            }
        }
        self.modifiers = input.modifiers();

        for event in events.iter() {
            self.handle_key(*event, power, damage);
        }

        // The pointer: hover, press, release, drag.
        let previous = self.hover;
        self.hover = self.hit_test(self.pointer.x, self.pointer.y);
        if previous != self.hover {
            damage.add(self.hit_bounds(previous));
            damage.add(self.hit_bounds(self.hover));
        }

        let left_down = self.pointer.buttons & Pointer::LEFT != 0;
        if left_down && self.pressed == Hit::None {
            self.pressed = self.hover;
            damage.add(self.hit_bounds(self.hover));
            if self.pressed != Hit::Field {
                if self.field_focused {
                    self.field_focused = false;
                    damage.add(self.field_rect());
                }
            }
            match self.pressed {
                Hit::Window(index) => self.take_window(index, damage),
                Hit::Rail(index) => self.select(index, damage),
                Hit::Toggle => {
                    self.grid = !self.grid;
                    damage.add_all();
                }
                Hit::Power => power.shutdown(),
                _ => {}
            }
        } else if !left_down && self.pressed != Hit::None {
            let released = self.pressed;
            self.pressed = Hit::None;
            damage.add(self.hit_bounds(released));
        }

        self.drag_windows(left_down, damage);

        if left_down && self.pressed == Hit::Slider {
            let slider = self.settings_slider_rect();
            let value = Slider::value_at(slider, self.pointer.x);
            if value != self.tint {
                self.tint = value;
                damage.add_all();
            }
        }

        self.animate(damage);
    }

    /// Everything a window's presence can change: its rectangle, and the
    /// shadow it drags with it.
    fn window_box(&self, index: usize) -> Rect {
        self.windows[index].rect.inset(-WINDOW_SHADOW_REACH)
    }

    /// Takes a window: it comes to the front, it takes the focus, and the
    /// pointer holds it where it was grabbed.
    fn take_window(&mut self, index: usize, damage: &mut Damage) {
        let was = self.focused;
        let rect = self.windows[index].rect;
        // The window's own box, before and after the raise: the stack order
        // decides which of two overlapping windows is visible, and the rim's
        // amount changes with the focus.
        damage.add(self.window_box(index));
        if was != index {
            self.focused = index;
            self.windows[index].repaint = true;
            self.windows[was].repaint = true;
            damage.add(self.window_box(was));
        }
        raise_to_top(&mut self.order, index);
        self.drag = Some(Drag {
            window: index,
            grab: (self.pointer.x - rect.x, self.pointer.y - rect.y),
        });
    }

    /// The drag, if there is one: the window follows the pointer by the grip
    /// it was taken with, kept inside the screen so its edges stay reachable.
    fn drag_windows(&mut self, left_down: bool, damage: &mut Damage) {
        let Some(drag) = self.drag else {
            return;
        };
        if !left_down {
            self.drag = None;
            if self.windows[drag.window].moving {
                self.windows[drag.window].moving = false;
                // The glass was left alone while it moved; now it settles onto
                // the backdrop it has arrived at.
                self.windows[drag.window].repaint = true;
            }
            return;
        }
        let rect = self.windows[drag.window].rect;
        let screen = self.layout.screen;
        let x = (self.pointer.x - drag.grab.0).clamp(screen.x, screen.right() - rect.w);
        let y = (self.pointer.y - drag.grab.1).clamp(screen.y, screen.bottom() - rect.h);
        if x == rect.x && y == rect.y {
            return;
        }
        // Only what changed: the strips the window left, the strips it
        // entered, and the shadows of both. A window's own pixels do not change
        // while it moves - its glass is frozen - so the middle of it, the part
        // that did not change, is not damaged at all.
        let after = Rect::new(x, y, rect.w, rect.h);
        for strip in moved_strips(rect, after) {
            damage.add(strip);
        }
        self.windows[drag.window].rect = after;
        self.windows[drag.window].moving = true;
    }

    fn hit_bounds(&self, hit: Hit) -> Rect {
        match hit {
            Hit::Rail(index) => self.rail_item_rect(index).inset(-space::XS),
            Hit::Window(index) => self.window_box(index),
            Hit::Row(index) => self.row_rect(index).inset(-space::XS),
            Hit::Toggle => self.settings_toggle_rect().inset(-space::XS),
            Hit::Slider => self.settings_slider_rect().inset(-space::SM),
            Hit::Field => self.field_rect().inset(-space::XS),
            Hit::Power => self.power_rect().inset(-space::XS),
            Hit::None => Rect::NOTHING,
        }
    }

    fn select(&mut self, index: usize, damage: &mut Damage) {
        if index >= View::ALL.len() {
            return;
        }
        self.view = View::ALL[index];
        let y = self.rail_item_rect(index).y as f32 + 12.0;
        self.indicator.to(y);
        self.content_arrival.jump(0.0);
        self.content_arrival.set(1.0, self.now, timing::BASE_MS, timing::CURVE_ENTER);
        damage.add(self.layout.main);
        damage.add(self.layout.rail);
        damage.add(self.hit_bounds(Hit::Toggle));
        damage.add(self.hit_bounds(Hit::Slider));
    }

    fn handle_key(&mut self, event: kit::service::KeyEvent, power: &mut dyn PowerService, damage: &mut Damage) {
        if !event.pressed {
            return;
        }
        self.keys_seen += 1;
        if let Key::Character(character) = event.key {
            self.last_key = character;
        }

        // Ctrl K focuses the command bar from anywhere.
        if event.modifiers.ctrl {
            if let Key::Character('k') = event.key {
                self.field_focused = true;
                damage.add(self.field_rect());
                return;
            }
        }

        if self.field_focused {
            match event.key {
                Key::Character(character) => {
                    self.field.push(character);
                    damage.add(self.field_rect());
                    // The input view mirrors this text; nothing else does.
                    if self.view == View::Input {
                        damage.add(self.layout.main);
                    }
                }
                Key::Backspace => {
                    self.field.backspace();
                    damage.add(self.field_rect());
                    if self.view == View::Input {
                        damage.add(self.layout.main);
                    }
                }
                Key::Escape => {
                    self.field_focused = false;
                    damage.add(self.field_rect());
                }
                Key::Enter => {
                    self.run_command(power, damage);
                }
                _ => {}
            }
            return;
        }

        // Otherwise the keyboard drives the rail, which is the only thing with
        // a selection in this stage.
        match event.key {
            Key::Up => {
                let index = self.selected_index();
                if index > 0 {
                    self.select(index - 1, damage);
                }
            }
            Key::Down => {
                let index = self.selected_index();
                if index + 1 < View::ALL.len() {
                    self.select(index + 1, damage);
                }
            }
            Key::Enter => {
                self.field_focused = true;
                damage.add(self.field_rect());
            }
            Key::Escape => {
                self.field.clear();
                damage.add(self.field_rect());
            }
            _ => {}
        }
    }

    fn selected_index(&self) -> usize {
        View::ALL
            .iter()
            .position(|view| *view == self.view)
            .unwrap_or(0)
    }

    fn run_command(&mut self, power: &mut dyn PowerService, damage: &mut Damage) {
        let mut command = [0u8; 48];
        let text = self.field.as_str();
        let length = text.len().min(command.len());
        command[..length].copy_from_slice(&text.as_bytes()[..length]);
        let command = core::str::from_utf8(&command[..length]).unwrap_or("");

        self.field.clear();
        self.notice.clear();
        let mut handled = true;
        match command {
            "grid" => {
                self.grid = !self.grid;
                self.notice.push_str("grid ");
                self.notice.push_str(if self.grid { "on" } else { "off" });
            }
            "power" => {
                power.shutdown();
            }
            "overview" => self.select(0, damage),
            "system" => self.select(1, damage),
            "input" => self.select(2, damage),
            "settings" => self.select(3, damage),
            "clear" => {
                self.notice.push_str("cleared");
            }
            "" => {}
            _ => {
                handled = false;
                self.notice.push_str("unknown command");
            }
        }
        if handled && !self.notice.as_str().is_empty() {
            self.notice_until = self.now + 2400;
        }
        if !handled {
            self.notice_until = self.now + 2400;
        }
        damage.add(self.field_rect());
        damage.add(self.layout.main);
    }

    /// Steps every animation by one frame and damages what moved.
    fn animate(&mut self, damage: &mut Damage) {
        // The frame interval is whatever the clock says; 16 ms is the target.
        let seconds = (self.stats.interval_ms / 1000.0).clamp(0.001, 0.05);

        if !self.indicator.settled() {
            self.indicator.step(seconds);
            damage.add(self.layout.rail);
        }

        for index in 0..self.hover_amounts.len() {
            let target = if self.hover == Hit::Rail(index) {
                1.0
            } else {
                0.0
            };
            self.hover_amounts[index].set(
                target,
                self.now,
                timing::FAST_MS,
                timing::CURVE_STANDARD,
            );
            let value = self.hover_amounts[index].value(self.now);
            if value != self.hover_painted[index] {
                self.hover_painted[index] = value;
                damage.add(self.rail_item_rect(index).inset(-space::XS));
            }
        }

        for index in 0..SERVICE_ROWS {
            let target = if self.hover == Hit::Row(index) {
                1.0
            } else {
                0.0
            };
            self.row_hover[index].set(target, self.now, timing::FAST_MS, timing::CURVE_STANDARD);
            let value = self.row_hover[index].value(self.now);
            if value != self.hover_painted[4 + index] {
                self.hover_painted[4 + index] = value;
                damage.add(self.row_rect(index).inset(-space::XS));
            }
        }

        let focus_target = if self.field_focused { 1.0 } else { 0.0 };
        self.field_focus
            .set(focus_target, self.now, timing::BASE_MS, timing::CURVE_STANDARD);
        let focus = self.field_focus.value(self.now);
        if focus != self.focus_painted {
            self.focus_painted = focus;
            damage.add(self.field_rect().inset(-space::XS));
        }

        let arrival = self.content_arrival.value(self.now);
        if arrival != self.arrival_painted {
            self.arrival_painted = arrival;
            damage.add(self.window_frame().content_rect(self.layout.main));
        }

        // The caret blinks on the beat, and it is an overlay like the sheen:
        // the canvas holds the field without it, so the frame it goes out is
        // restored from the canvas and the frame it comes back is drawn on
        // top. Either way the damage is the caret's own rectangle, not the
        // field's.
        if self.field_focused {
            let phase = (self.now % timing::CARET_BLINK_MS) < timing::CARET_BLINK_MS / 2;
            if phase != self.caret_on {
                self.caret_on = phase;
                damage.add_overlay(self.caret_rect().inset(-1));
            }
        }

        if !self.notice.as_str().is_empty() && self.now > self.notice_until {
            self.notice.clear();
            damage.add(self.field_rect());
        }
    }

    // -----------------------------------------------------------------------
    // Paint. Everything below is clipped to `region`, which is a damaged area.
    // -----------------------------------------------------------------------

    pub fn paint(&self, screen: &Surface, region: Rect) {
        self.paint_rail(screen, region);
        self.paint_main(screen, region);
        self.paint_right(screen, region);
        self.paint_bar(screen, region);
        if self.grid {
            self.paint_grid(screen, region);
        }
    }

    /// The pixels that change when the disc moves: the four bands of the old
    /// and new boxes that the two do not share. They are disjoint, so they stay
    /// four regions instead of merging into the whole box, and a five-pixel
    /// step repaints six thousand pixels rather than a hundred thousand. What
    /// the bands leave out is the interior both discs cover, where a step that
    /// size moves the gradient by less than one level out of the sheen's
    /// eighteen.
    fn crescent_bands(before: Rect, after: Rect) -> [Rect; 4] {
        let mut bands = [Rect::NOTHING; 4];
        let left = before.x.min(after.x);
        let right = before.right().max(after.right());
        let overlap_top = before.y.max(after.y);
        let overlap_height = before.bottom().min(after.bottom()) - overlap_top;
        let mut count = 0;
        if after.y > before.y {
            bands[count] = Rect::new(left, before.y, right - left, after.y - before.y);
            count += 1;
        }
        if after.bottom() < before.bottom() {
            bands[count] = Rect::new(left, after.bottom(), right - left, before.bottom() - after.bottom());
            count += 1;
        }
        if after.x > before.x {
            bands[count] = Rect::new(before.x, overlap_top, after.x - before.x, overlap_height);
            count += 1;
        }
        if after.right() < before.right() {
            bands[count] = Rect::new(after.right(), overlap_top, before.right() - after.right(), overlap_height);
            count += 1;
        }
        bands
    }

    /// Where the command bar's caret sits, which is the whole of what a blink
    /// damages.
    fn caret_rect(&self) -> Rect {
        Field {
            text: self.field.as_str(),
            placeholder: "",
            caret_on: true,
        }
        .caret_rect(self.field_rect())
    }

    /// The caret, drawn over the field on the screen. Only the bar has one:
    /// the field in the input view is a second view of the same buffer, and it
    /// is repainted whole whenever that view is on screen.
    fn paint_caret(&self, screen: &Surface, clip: Rect) {
        if !self.field_focused {
            return;
        }
        let rect = self.field_rect();
        if !rect.overlaps(clip) {
            return;
        }
        Field {
            text: self.field.as_str(),
            placeholder: "",
            caret_on: self.caret_on,
        }
        .paint_caret(
            screen,
            rect,
            State {
                hover: if self.hover == Hit::Field { 1.0 } else { 0.0 },
                press: if self.pressed == Hit::Field { 1.0 } else { 0.0 },
                focus: self.field_focus.value(self.now),
                disabled: false,
            },
            clip,
        );
    }

    /// The disc the pointer-driven sheen covers, which is what has to be
    /// repainted when it moves.
    fn sheen_bounds(&self) -> Rect {
        let r = SHEEN_RADIUS;
        Rect::new(self.sheen_x as i32 - r, self.sheen_y as i32 - r, r * 2, r * 2)
    }

    /// Everything drawn above the cached panels and their content: the sheen,
    /// which follows the pointer, and the slow one under it that keeps the
    /// glass alive when nothing is touched. Clipped to the panels, so a
    /// highlight only ever appears where there is glass.
    pub fn paint_overlay(&self, screen: &Surface, clip: Rect) {
        self.paint_caret(screen, clip);
        let bounds = self.sheen_bounds();
        if !bounds.overlaps(clip) {
            return;
        }
        let phase = (self.now % SHEEN_DRIFT_MS) as i32;
        let half = (SHEEN_DRIFT_MS / 2) as i32;
        let span = (half / 2).max(1);
        let drift_x = self.sheen_x as i32 + triangle(phase, half) * SHEEN_DRIFT_X / span;
        let drift_y = self.sheen_y as i32 + triangle(phase + half / 2, half) * SHEEN_DRIFT_Y / span;
        for panel in [self.layout.rail, self.layout.main, self.layout.right, self.layout.bar] {
            let left = panel.x.max(bounds.x).max(clip.x);
            let top = panel.y.max(bounds.y).max(clip.y);
            let right = panel.right().min(bounds.right()).min(clip.right());
            let bottom = panel.bottom().min(bounds.bottom()).min(clip.bottom());
            if right <= left || bottom <= top {
                continue;
            }
            let centre_x = self.sheen_x as i32;
            let centre_y = self.sheen_y as i32;
            for y in top..bottom {
                let dy = y - centre_y;
                let drift_dy = y - drift_y;
                for x in left..right {
                    let dx = x - centre_x;
                    let d2 = dx * dx + dy * dy;
                    let mut alpha = if (d2 as u32) < SHEEN_R2 { SHEEN_POINTER[d2 as usize] } else { 0 };
                    let drift_dx = x - drift_x;
                    let drift_d2 = drift_dx * drift_dx + drift_dy * drift_dy;
                    if (drift_d2 as u32) < SHEEN_R2 {
                        alpha = alpha.saturating_add(SHEEN_DRIFT[drift_d2 as usize]);
                    }
                    if alpha == 0 {
                        continue;
                    }
                    screen.blend(x, y, Color::rgba(0xff, 0xff, 0xff, alpha));
                }
            }
        }
    }

    fn paint_rail(&self, screen: &Surface, clip: Rect) {
        let rail = self.layout.rail;
        if !rail.overlaps(clip) {
            return;
        }

        for (index, view) in View::ALL.iter().enumerate() {
            let rect = self.rail_item_rect(index);
            if !rect.overlaps(clip) {
                continue;
            }
            let selected = *view == self.view;
            let hover = self.hover_amounts[index].value(self.now);
            let state = State {
                hover,
                press: if self.pressed == Hit::Rail(index) { 1.0 } else { 0.0 },
                focus: 0.0,
                disabled: false,
            };
            RailItem {
                icon: view.icon(),
                selected,
            }
            .paint(screen, rect, state, clip);
        }

        // The power button sits at the bottom of the rail, away from the rest.
        let power = self.power_rect();
        if power.overlaps(clip) {
            let state = State::from_flags(self.hover == Hit::Power, self.pressed == Hit::Power, false, false);
            RailItem {
                icon: Icon::Power,
                selected: false,
            }
            .paint(screen, power, state, clip);
        }
    }

    fn paint_main(&self, screen: &Surface, clip: Rect) {
        let panel = self.layout.main;
        if !panel.overlaps(clip) {
            return;
        }
        let frame = self.window_frame();
        frame.paint(screen, panel, State::DEFAULT, clip);

        let content = frame.content_rect(panel);
        if !content.overlaps(clip) {
            return;
        }

        // The content arrives after a view change: it fades and lifts.
        let arrival = self.content_arrival.value(self.now);
        let offset = ((1.0 - arrival) * 8.0) as i32;
        let content = Rect::new(content.x, content.y + offset, content.w, content.h);
        let alpha = (arrival.clamp(0.0, 1.0) * 255.0) as u8;

        match self.view {
            View::Overview => self.paint_overview(screen, content, alpha, clip),
            View::System => self.paint_system(screen, content, alpha, clip),
            View::Input => self.paint_input(screen, content, alpha, clip),
            View::Settings => self.paint_settings(screen, content, alpha, clip),
        }
    }

    fn paint_overview(&self, screen: &Surface, content: Rect, alpha: u8, clip: Rect) {
        let mut greeting = Buf::new();
        greeting.push_str(greeting_for(self.wall));
        greeting.push_str(", ");
        greeting.push_str(GREETING_NAME);
        text::draw(
            screen,
            content.x,
            content.y + typography::HEADING.ascent(),
            greeting.as_str(),
            typography::HEADING,
            color::TEXT_PRIMARY.with_alpha(alpha),
            clip,
        );
        text::draw(
            screen,
            content.x,
            content.y + typography::HEADING.line_height() + space::XS + typography::CAPTION.ascent(),
            "The kernel, its memory and its interrupts",
            typography::CAPTION,
            color::TEXT_TERTIARY.with_alpha(alpha),
            clip,
        );

        // Three cards: the numbers that answer "is it alive".
        let mut uptime = Buf::new();
        uptime.push_clock(self.now - self.started);
        let mut frame = Buf::new();
        frame.push_fixed2(self.stats.frame_ms).push_str(" ms");
        let mut frames = Buf::new();
        frames.push_u64(self.stats.frames);
        let cards: [(&str, &str, &str); 3] = [
            ("UPTIME", uptime.as_str(), "since boot"),
            ("FRAME", frame.as_str(), "last frame"),
            ("FRAMES", frames.as_str(), "drawn"),
        ];
        for (index, (label, value, note)) in cards.iter().enumerate() {
            let rect = self.card_rect(index);
            if !rect.overlaps(clip) {
                continue;
            }
            Card.paint(screen, rect, State::DEFAULT, clip);
            text::draw(
                screen,
                rect.x + space::LG,
                rect.y + space::LG + typography::MICRO.ascent(),
                label,
                typography::MICRO,
                color::TEXT_TERTIARY.with_alpha(alpha),
                clip,
            );
            text::draw(
                screen,
                rect.x + space::LG,
                rect.y + rect.h - space::LG - space::SM,
                value,
                typography::NUMERIC,
                color::TEXT_PRIMARY.with_alpha(alpha),
                clip,
            );
            text::draw_right(
                screen,
                rect.right() - space::LG,
                rect.y + rect.h - space::LG - space::SM,
                note,
                typography::MICRO,
                color::TEXT_TERTIARY.with_alpha(alpha),
                clip,
            );
        }

        // The services, as they actually are.
        let rows = [
            ("Input", self.input_description, Icon::Input),
            ("Clock", self.clock_source, Icon::Performance),
            ("Storage", self.storage_label, Icon::Folder),
            ("Display", self.display.firmware, Icon::File),
        ];
        for (index, (title, detail, icon)) in rows.iter().enumerate() {
            let rect = self.row_rect(index);
            if !rect.overlaps(clip) {
                continue;
            }
            // The band first, full-bleed across the panel, then the row's own
            // type on top of it. Its rectangle comes from the row's own rect at
            // paint time - the same one the icon and the label use - so it
            // cannot drift from the row when the layout moves. The selected row
            // carries a full step and a hovered one a fraction of it.
            // One band, on the selected row, and none on hover: a second band
            // under the pointer one row away reads as a two-row selection.
            let amount = if index == self.selected_row { 1.0 } else { 0.0 };
            if amount > 0.0 {
                let band = Rect::new(self.layout.main.x, rect.y, self.layout.main.w, rect.h);
                if band.overlaps(clip) {
                    screen.fill_rect(
                        band,
                        color::SELECTION
                            .with_alpha((amount * color::SELECTION.a as f32) as u8),
                    );
                }
            }
            ListRow {
                title,
                detail,
                icon: Some(*icon),
                selected: index == self.selected_row,
            }
            .paint(
                screen,
                rect,
                State {
                    hover: self.row_hover[index].value(self.now),
                    press: 0.0,
                    focus: 0.0,
                    disabled: false,
                },
                clip,
            );
        }
    }

    fn paint_system(&self, screen: &Surface, content: Rect, alpha: u8, clip: Rect) {
        let rows: [(&str, Buf); 5] = [
            ("Resolution", display_text(self.display)),
            ("Firmware", static_text(self.display.firmware)),
            ("First frame", millis_text(self.stats.boot_ms)),
            ("Kernel", millis_text(self.stats.kernel_ms)),
            ("Bootloader", millis_text(self.stats.bootloader_ms)),
        ];
        let mut y = content.y;
        for (title, detail) in rows {
            let rect = Rect::new(content.x, y, content.w, ListRow::HEIGHT);
            if rect.overlaps(clip) {
                ListRow {
                    title,
                    detail: detail.as_str(),
                    icon: None,
                    selected: false,
                }
                .paint(screen, rect, State::DEFAULT, clip);
            }
            y += ListRow::HEIGHT;
        }

        let card = Rect::new(content.x, y + space::LG, content.w, 120);
        if card.overlaps(clip) {
            Card.paint(screen, card, State::DEFAULT, clip);
            text::draw(
                screen,
                card.x + space::LG,
                card.y + space::LG + typography::MICRO.ascent(),
                "BOOT, MEASURED FROM POWER-ON",
                typography::MICRO,
                color::TEXT_TERTIARY.with_alpha(alpha),
                clip,
            );
            let mut breakdown = Buf::new();
            breakdown
                .push_str("firmware ")
                .push_millis(self.stats.firmware_ms)
                .push_str("  +  bootloader ")
                .push_millis(self.stats.bootloader_ms)
                .push_str("  +  kernel ")
                .push_millis(self.stats.kernel_ms);
            text::draw(
                screen,
                card.x + space::LG,
                card.y + space::LG + typography::MICRO.line_height() + space::SM + typography::BODY.ascent(),
                breakdown.as_str(),
                typography::BODY,
                color::TEXT_SECONDARY.with_alpha(alpha),
                clip,
            );
        }
    }

    fn paint_input(&self, screen: &Surface, content: Rect, alpha: u8, clip: Rect) {
        let mut pointer = Buf::new();
        pointer
            .push_u64(self.pointer.x.max(0) as u64)
            .push_str(", ")
            .push_u64(self.pointer.y.max(0) as u64);

        let mut buttons = Buf::new();
        buttons.push_str(match self.pointer.buttons & 0b111 {
            0 => "none",
            1 => "left",
            2 => "right",
            3 => "left + right",
            4 => "middle",
            _ => "several",
        });

        let mut modifiers = Buf::new();
        if self.modifiers.ctrl {
            modifiers.push_str("ctrl ");
        }
        if self.modifiers.shift {
            modifiers.push_str("shift ");
        }
        if self.modifiers.alt {
            modifiers.push_str("alt ");
        }
        if self.modifiers.gui {
            modifiers.push_str("gui ");
        }
        if modifiers.as_str().is_empty() {
            modifiers.push_str("none");
        }

        let mut last_key = Buf::new();
        match self.last_key {
            ' ' => {
                last_key.push_str("space");
            }
            '\0' => {
                last_key.push_str("none");
            }
            character => {
                let mut encoded = [0u8; 4];
                last_key.push_str(character.encode_utf8(&mut encoded));
            }
        }

        let mut keys = Buf::new();
        keys.push_u64(self.keys_seen);

        let rows: [(&str, &str); 6] = [
            ("Pointer", pointer.as_str()),
            ("Buttons", buttons.as_str()),
            ("Modifiers", modifiers.as_str()),
            ("Last key", last_key.as_str()),
            ("Keys seen", keys.as_str()),
            ("Device", self.input_description),
        ];
        let mut y = content.y;
        for (title, detail) in rows {
            let rect = Rect::new(content.x, y, content.w, ListRow::HEIGHT);
            if rect.overlaps(clip) {
                ListRow {
                    title,
                    detail,
                    icon: None,
                    selected: false,
                }
                .paint(screen, rect, State::DEFAULT, clip);
            }
            y += ListRow::HEIGHT;
        }

        // The same text the command bar holds, in a field of its own: one
        // buffer, two places it is shown.
        let field = Rect::new(content.x, y + space::LG, content.w, Field::HEIGHT);
        if field.overlaps(clip) {
            let caret_on = (self.now % timing::CARET_BLINK_MS) < timing::CARET_BLINK_MS / 2;
            Field {
                text: self.field.as_str(),
                placeholder: "shared with the command bar",
                caret_on,
            }
            .paint(
                screen,
                field,
                State {
                    hover: 0.0,
                    press: 0.0,
                    focus: self.field_focus.value(self.now),
                    disabled: false,
                },
                clip,
            );
            text::draw(
                screen,
                field.x,
                field.bottom() + space::SM + typography::MICRO.ascent(),
                "ctrl k focuses it from anywhere, esc leaves it, enter runs the command",
                typography::MICRO,
                color::TEXT_TERTIARY.with_alpha(alpha),
                clip,
            );
        }
    }

    fn paint_settings(&self, screen: &Surface, content: Rect, alpha: u8, clip: Rect) {
        text::draw(
            screen,
            content.x,
            content.y + typography::BODY.ascent(),
            "Layout grid",
            typography::BODY,
            color::TEXT_PRIMARY.with_alpha(alpha),
            clip,
        );
        text::draw(
            screen,
            content.x,
            content.y + typography::BODY.line_height() + typography::MICRO.ascent(),
            "the spacing scale, made visible",
            typography::MICRO,
            color::TEXT_TERTIARY.with_alpha(alpha),
            clip,
        );
        let toggle = self.settings_toggle_rect();
        Toggle { on: self.grid }.paint(
            screen,
            toggle,
            State::from_flags(self.hover == Hit::Toggle, self.pressed == Hit::Toggle, false, false),
            clip,
        );

        let slider = self.settings_slider_rect();
        Slider { value: self.tint }.paint(
            screen,
            slider,
            State::from_flags(self.hover == Hit::Slider, self.pressed == Hit::Slider, false, false),
            clip,
        );
        let mut value = Buf::new();
        value
            .push_str("Panel tint ")
            .push_u64(self.tint as u64)
            .push_str(" / 255");
        text::draw(
            screen,
            slider.x,
            slider.y - space::SM,
            value.as_str(),
            typography::MICRO,
            color::TEXT_TERTIARY.with_alpha(alpha),
            clip,
        );

        let button = self.settings_button_rect();
        Button::secondary("Power off").paint(
            screen,
            button,
            State::from_flags(false, false, false, false),
            clip,
        );
        text::draw(
            screen,
            button.right() + space::MD,
            text::baseline_in(button, typography::MICRO),
            "ACPI, through the power service",
            typography::MICRO,
            color::TEXT_TERTIARY.with_alpha(alpha),
            clip,
        );
    }

    fn paint_right(&self, screen: &Surface, clip: Rect) {
        let panel = self.layout.right;
        if !panel.overlaps(clip) {
            return;
        }
        let x = panel.x + layout::PANEL_PADDING;
        let right = panel.right() - layout::PANEL_PADDING;
        let width = right - x;
        let mut y = panel.y + layout::PANEL_PADDING;

        text::draw(
            screen,
            x,
            y + typography::MICRO.ascent(),
            "PERFORMANCE",
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );
        y += typography::MICRO.line_height() + space::MD;

        // The frame time, as the largest number on the screen.
        let mut frame = Buf::new();
        frame.push_fixed2(self.stats.frame_ms);
        text::draw(
            screen,
            x,
            y + typography::HEADING.ascent(),
            frame.as_str(),
            typography::HEADING,
            color::TEXT_PRIMARY,
            clip,
        );
        let value_width = text::width(frame.as_str(), typography::HEADING);
        text::draw(
            screen,
            x + value_width + space::SM,
            y + typography::HEADING.ascent(),
            "ms",
            typography::CAPTION,
            color::TEXT_TERTIARY,
            clip,
        );
        y += typography::HEADING.line_height() + space::SM;

        // The caption carries the glass rebuild's cost. It sits here rather
        // than in the rows below because the rows are a fixed grid with a chart
        // under them, and one more row moves everything below it.
        let mut caption = Buf::new();
        caption
            .push_str("render and present, glass ")
            .push_fixed2(self.stats.glass_ms)
            .push_str(" ms");
        text::draw(
            screen,
            x,
            y + typography::MICRO.ascent(),
            caption.as_str(),
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );
        y += typography::MICRO.line_height() + space::LG;

        // The numbers that go with it.
        let mut interval = Buf::new();
        interval.push_fixed2(self.stats.interval_ms).push_str(" ms");
        let mut damaged = Buf::new();
        damaged.push_u64(self.stats.damaged as u64);
        let mut area = Buf::new();
        area.push_u64(self.stats.damage_area.max(0) as u64).push_str(" px");
        let mut frames = Buf::new();
        frames.push_u64(self.stats.frames);
        let mut fps = Buf::new();
        if self.stats.interval_ms > 0.0 {
            fps.push_fixed2(1000.0 / self.stats.interval_ms).push_str(" fps");
        } else {
            fps.push_str("-- fps");
        }

        let mut ticks = Buf::new();
        ticks.push_u64(self.stats.ticks);

        let mut irqs = Buf::new();
        irqs.push_u64(self.stats.interrupts);

        // Named sections, each with one number that is the eye's first stop.
        // A long column of label/value pairs has no first stop anywhere, which
        // is what made this panel read as a dump rather than as a report.
        let frame_rows: [(&str, &str); 4] = [
            ("interval", interval.as_str()),
            ("regions", damaged.as_str()),
            ("area", area.as_str()),
            ("frames", frames.as_str()),
        ];
        let scheduler_rows: [(&str, &str); 3] = [
            ("ticks", ticks.as_str()),
            ("irqs", irqs.as_str()),
            ("rate", fps.as_str()),
        ];
        let sections: [(&str, &[(&str, &str)]); 2] =
            [("FRAME", &frame_rows), ("SCHEDULER", &scheduler_rows)];
        for (section, rows) in sections {
            text::draw(
                screen,
                x,
                y + typography::MICRO.ascent(),
                section,
                typography::MICRO,
                color::TEXT_TERTIARY,
                clip,
            );
            // The heading advances by the value's own line, not the caption's:
            // a caption line is shorter than a numeric one, so the first row
            // rode up into the second section's heading.
            y += typography::NUMERIC.line_height() + space::XS;
            for (index, (label, value)) in rows.iter().enumerate() {
                text::draw(
                    screen,
                    x,
                    y + typography::MICRO.ascent(),
                    label,
                    typography::MICRO,
                    color::TEXT_TERTIARY,
                    clip,
                );
                text::draw_right(
                    screen,
                    right,
                    y + typography::NUMERIC.ascent(),
                    value,
                    typography::NUMERIC,
                    if index == 0 {
                        color::TEXT_PRIMARY
                    } else {
                        color::TEXT_SECONDARY
                    },
                    clip,
                );
                y += typography::NUMERIC.line_height() + space::SM;
            }
            // A section gap is the larger step; the rows inside it are the
            // smaller one.
            y += space::LG;
        }

        // The frame-time history: one bar per frame, newest on the right.
        y += space::SM;
        let chart = Rect::new(x, y, width, 56);
        if chart.overlaps(clip) {
            self.paint_history(screen, chart, clip);
        }
        y += chart.h + space::LG;

        // Boot, measured.
        text::draw(
            screen,
            x,
            y + typography::MICRO.ascent(),
            "BOOT",
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );
        y += typography::MICRO.line_height() + space::SM;
        let boot = millis_text(self.stats.boot_ms);
        text::draw(
            screen,
            x,
            y + typography::NUMERIC.ascent(),
            boot.as_str(),
            typography::NUMERIC,
            color::TEXT_PRIMARY,
            clip,
        );
        y += typography::NUMERIC.line_height() + space::XS;
        text::draw(
            screen,
            x,
            y + typography::MICRO.ascent(),
            "power-on to first frame",
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );

        // Memory, from the frame allocator. The numbers are pages of 4 KiB.
        y += typography::MICRO.line_height() + space::LG;
        text::draw(
            screen,
            x,
            y + typography::MICRO.ascent(),
            "MEMORY",
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );
        y += typography::MICRO.line_height() + space::SM;
        let mut frames = Buf::new();
        frames.push_u64(self.stats.memory_free).push_str(" free");
        text::draw(
            screen,
            x,
            y + typography::NUMERIC.ascent(),
            frames.as_str(),
            typography::NUMERIC,
            color::TEXT_PRIMARY,
            clip,
        );
        y += typography::NUMERIC.line_height() + space::XS;
        let mut detail = Buf::new();
        detail
            .push_u64(self.stats.memory_used)
            .push_str(" used, ")
            .push_u64(self.stats.memory_reserved)
            .push_str(" reserved");
        text::draw(
            screen,
            x,
            y + typography::MICRO.ascent(),
            detail.as_str(),
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );

        // What the text is made of, at the bottom of the panel.
        let footer_y = panel.bottom() - layout::PANEL_PADDING - typography::MICRO.line_height();
        text::draw(
            screen,
            x,
            footer_y + typography::MICRO.ascent(),
            "IBM PLEX SANS / MONO",
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );
        text::draw(
            screen,
            x,
            footer_y + typography::MICRO.ascent() - typography::MICRO.line_height() - space::XS,
            "6 styles, 105 glyphs, OFL",
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );
    }

    fn paint_history(&self, screen: &Surface, chart: Rect, clip: Rect) {
        // Nothing a bar does may leave the chart: a sample far above the scale
        // would otherwise draw a line up through the text above it.
        let clip = clip.intersect(chart);
        if clip.is_empty() {
            return;
        }
        // The scale is the slowest frame in the window, with a floor so a fast
        // machine does not turn every bar into a full-height one.
        let mut peak = 8.0f32;
        for index in 0..self.stats.history_len() {
            peak = peak.max(self.stats.sample(index));
        }
        let bars = 48;
        let gap = 2;
        let bar_width = (chart.w - (bars - 1) * gap) / bars;
        for index in 0..bars {
            let sample = if (index as usize) < self.stats.history_len() {
                self.stats.sample(index as usize)
            } else {
                0.0
            };
            let height = (((sample / peak) * chart.h as f32) as i32).clamp(1, chart.h);
            let x = chart.x + index as i32 * (bar_width + gap);
            let rect = Rect::new(x, chart.bottom() - height, bar_width, height.max(1));
            if !rect.overlaps(clip) {
                continue;
            }
            Shape::RoundedRect { rect, radius: 1 }.fill(
                screen,
                if index + 4 >= bars {
                    color::ACCENT
                } else {
                    color::ACCENT_FAINT
                },
                clip,
            );
        }
    }

    fn paint_bar(&self, screen: &Surface, clip: Rect) {
        let bar = self.layout.bar;
        if !bar.overlaps(clip) {
            return;
        }

        let field_rect = self.field_rect();
        let focus = self.field_focus.value(self.now);
        let state = State {
            hover: if self.hover == Hit::Field { 1.0 } else { 0.0 },
            press: if self.pressed == Hit::Field { 1.0 } else { 0.0 },
            focus,
            disabled: false,
        };
        // No caret here: it blinks, so it is drawn in the overlay pass where a
        // blink costs its own two pixels rather than this whole field.
        Field {
            text: self.field.as_str(),
            placeholder: "Type a command",
            caret_on: false,
        }
        .paint(screen, field_rect, state, clip);

        // The hint, or what the last command said.
        let hint = if !self.notice.as_str().is_empty() {
            self.notice.as_str()
        } else {
            "grid \u{00b7} power \u{00b7} overview \u{00b7} system \u{00b7} input"
        };
        text::draw(
            screen,
            field_rect.right() + space::LG,
            text::baseline_in(field_rect, typography::MICRO),
            hint,
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );

        // The keyboard shortcut, as a key cap.
        let hint_rect = Rect::new(
            field_rect.right() - text::width("CTRL K", typography::MICRO) - space::MD - space::SM,
            field_rect.y + (field_rect.h - 18) / 2,
            text::width("CTRL K", typography::MICRO) + space::SM,
            18,
        );
        if focus < 0.5 && hint_rect.overlaps(clip) {
            Shape::RoundedRect {
                rect: hint_rect,
                radius: radius::XS,
            }
            .fill(screen, color::RAISED, clip);
            text::draw_centered(
                screen,
                hint_rect.x + hint_rect.w / 2,
                text::baseline_in(hint_rect, typography::MICRO),
                "CTRL K",
                typography::MICRO,
                color::TEXT_TERTIARY,
                clip,
            );
        }

        // The clock, at the right end of the bar.
        let mut clock = Buf::new();
        match self.wall {
            Some(wall) => {
                clock
                    .push_padded(wall.hours as u64, 2)
                    .push_str(":")
                    .push_padded(wall.minutes as u64, 2)
                    .push_str(" ")
                    .push_str(wall.label);
            }
            None => {
                clock.push_str("uptime ").push_clock(self.now - self.started);
            }
        }
        text::draw_right(
            screen,
            bar.right() - space::XL,
            text::baseline_in(bar, typography::NUMERIC),
            clock.as_str(),
            typography::NUMERIC,
            color::TEXT_SECONDARY,
            clip,
        );
    }

    fn paint_grid(&self, screen: &Surface, clip: Rect) {
        let area = self.layout.screen;

        // The baseline grid: one line every two units of the spacing scale.
        // These are one-pixel lines, so they are filled rather than rasterised
        // as a shape: no antialiasing is needed for an axis-aligned line, and
        // a stroke would walk the whole damaged region once per line.
        let step = space::SM;
        let mut y = area.y;
        while y < area.bottom() {
            let line = Rect::new(area.x, y, area.w, 1).intersect(clip);
            if !line.is_empty() {
                screen.fill_rect(line, color::GRID);
            }
            y += step;
        }

        // The column grid: twelve columns with a gutter between them, which is
        // what the four zones are laid out on.
        let columns = 12;
        let gutter = layout::GUTTER;
        let width = (area.w - 2 * layout::MARGIN - (columns - 1) * gutter) / columns;
        for index in 0..columns {
            let x = area.x + layout::MARGIN + index * (width + gutter);
            let column =
                Rect::new(x, area.y + layout::MARGIN, 1, area.h - 2 * layout::MARGIN).intersect(clip);
            if !column.is_empty() {
                screen.fill_rect(column, color::GRID_STRONG);
            }
        }
    }

    /// The place behind the desktop, from the theme. It is neutral grey, and
    /// a theme file can replace every part of it.
    /// The direction from a panel's centre to the scene's light, in
    /// thousandths. The rim uses it, so moving the light in the scene moves
    /// every rim with it and nobody edits a number.
    pub fn light_direction(&self, _index: usize) -> (i32, i32) {
        let (x, y) = self.scene_light();
        ((x * 1000.0) as i32, (y * 1000.0) as i32)
    }

    /// The one light axis: the direction from the middle of the screen toward
    /// the scene's light, with its longer component at one.
    ///
    /// One axis for every surface. The direction used to be taken from each
    /// panel's own centre, so the rail - which sits to the left of the light -
    /// had its left edge on the shadow side, and the right panel, further
    /// away, had an edge several times as bright. A room has one light; every
    /// surface in it is lit from the same direction.
    pub fn scene_light(&self) -> (f32, f32) {
        let screen = self.layout.screen;
        let scene = self.theme.scene;
        let dx = (scene.light_x - (screen.x + screen.w / 2)) as f32;
        let dy = (scene.light_y - (screen.y + screen.h / 2)) as f32;
        let longest = dx.abs().max(dy.abs()).max(1.0);
        (dx / longest, dy / longest)
    }

    pub fn scene(&self) -> Scene {
        self.theme.scene
    }

    pub fn layers(&self) -> [&Glass; PANEL_COUNT] {
        [
            &self.glass[RAIL_PANEL],
            &self.glass[MAIN_PANEL],
            &self.glass[RIGHT_PANEL],
            &self.glass[BAR_PANEL],
        ]
    }

    /// Where a window is, right now.
    pub fn window_rect(&self, index: usize) -> Rect {
        self.windows[index].rect
    }

    /// The stack, bottom first: what the compositor paints in this order.
    pub fn window_order(&self) -> [usize; WINDOW_COUNT] {
        self.order
    }

    pub fn window_focused(&self, index: usize) -> bool {
        self.focused == index
    }

    /// How far this window's rim stands above its face: the focused window
    /// carries the full lift, an unfocused one a smaller step of the same
    /// expression.
    pub fn window_lift(&self, index: usize) -> f32 {
        if self.focused == index {
            RIM_LIFT_FOCUSED
        } else {
            RIM_LIFT_UNFOCUSED
        }
    }

    /// Whether this window's glass has to be built again: it moved and came to
    /// rest, or its focus changed, so what it refracts or how bright its edge
    /// is has moved on.
    pub fn window_repaint_due(&self, index: usize) -> bool {
        self.windows[index].repaint
    }

    pub fn window_repainted(&mut self, index: usize) {
        self.windows[index].repaint = false;
    }

    pub fn now(&self) -> u64 {
        self.now
    }

    /// The part of the right panel whose numbers change, so the frame loop can
    /// repaint the readout without repainting the whole panel.
    pub fn readout_rect(&self) -> Rect {
        let panel = self.layout.right;
        // The header, the big number and the rows: the chart is damaged
        // separately, and the boot block below it never changes.
        Rect::new(panel.x, panel.y, panel.w, 290)
    }

    /// The frame-time chart, which changes whenever a sample is added.
    pub fn chart_rect(&self) -> Rect {
        let panel = self.layout.right;
        Rect::new(panel.x, panel.y + 300, panel.w, 70)
    }

    /// The three summary cards carry the same live numbers as the right
    /// panel, so they have to be repainted on the same beat; a card that only
    /// updates when something else happens to damage it is a lie.
    pub fn live_cards_rect(&self) -> Rect {
        if self.view != View::Overview {
            return Rect::NOTHING;
        }
        // Only the values move: the labels, the cards and their notes stay
        // put, so the damage is the strip the values sit in.
        let mut area = Rect::NOTHING;
        for index in 0..3 {
            let card = self.card_rect(index);
            area = area.union(Rect::new(
                card.x + space::LG,
                card.y + card.h - space::LG - space::SM - typography::NUMERIC.line_height(),
                card.w - 2 * space::LG,
                typography::NUMERIC.line_height() + space::XS,
            ));
        }
        area
    }

    /// The clock at the right end of the command bar.
    pub fn bar_clock_rect(&self) -> Rect {
        let bar = self.layout.bar;
        Rect::new(bar.right() - 200, bar.y, 200, bar.h)
    }
}

impl FrameStats {
    pub fn history_len(&self) -> usize {
        self.history_len
    }
}

/// Whose machine this is. The greeting is the one place the desktop says it.
const GREETING_NAME: &str = "Youssef";

fn greeting_for(wall: Option<WallClock>) -> &'static str {
    match wall {
        Some(wall) if wall.hours < 12 => "Good morning",
        Some(wall) if wall.hours < 18 => "Good afternoon",
        Some(_) => "Good evening",
        None => "Hello",
    }
}

fn millis_text(millis: Option<u64>) -> Buf {
    let mut buffer = Buf::new();
    buffer.push_millis(millis);
    buffer
}

fn static_text(text: &'static str) -> Buf {
    let mut buffer = Buf::new();
    buffer.push_str(text);
    buffer
}

fn display_text(display: DisplayInfo) -> Buf {
    let mut buffer = Buf::new();
    buffer
        .push_u64(display.width as u64)
        .push_str(" x ")
        .push_u64(display.height as u64)
        .push_str(", ")
        .push_u64(display.bits_per_pixel as u64)
        .push_str(" bpp");
    buffer
}

/// A triangle wave from -1 to 1, in integers: what a sine would do here, and
/// what the scene's ridges already use.
fn triangle(phase: i32, half: i32) -> i32 {
    let period = (half * 2).max(1);
    let t = phase.rem_euclid(period);
    if t <= half {
        t - half / 2
    } else {
        half + half / 2 - t
    }
}
