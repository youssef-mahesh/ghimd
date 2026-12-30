//! The compositor: what to draw, and more importantly what *not* to draw.
//!
//! A frame is not repainted in full. Callers mark the rectangles that changed
//! (`Damage::add`), and `present` walks that list, copying the static backplate
//! and the cached glass panels only where they overlap the damage, then asking
//! the shell to draw its content there, then drawing the cursor.
//!
//! Two caches make that affordable. The **backplate** is the background
//! gradient, the soft lights in it and the panels' shadows: nothing behind a
//! panel changes in this stage, so it is composited once. Each **panel** is a
//! finished piece of glass, cached by `Glass`. Both are invalidated explicitly
//! the day something behind them moves.
//!
//! The cursor is drawn here rather than by the shell because it is the one
//! thing that is always on top of everything.

use gfx::blend::{Blend, Color};
use glass::glass::{Glass, Shadow, ShadowWork};
use gfx::shape::{self, Shape};
use abi::surface::{Rect, Surface};
use tokens::tokens::{color, stroke};

/// A soft coloured light in the background. It exists so the glass has
/// something to blur, and it encodes where the light in the room comes from.
pub struct Blob {
    pub center_x: i32,
    pub center_y: i32,
    pub radius: i32,
    pub color: Color,
}

/// A list of rectangles that need redrawing.
///
/// There are two kinds, and the difference is real rather than a flag. Content
/// damage means something underneath changed and the region has to be painted
/// again. Overlay damage means the pixels underneath are exactly what they
/// were and only the layer above moved: the sheen, the cursor, a highlight.
/// The compositor satisfies overlay damage from the canvas and never calls the
/// content paint, which is what makes a moving highlight affordable.
///
/// Content always wins: an overlay rectangle that a content rectangle touches
/// is dropped, because the content repaint draws the overlay again anyway.
/// Erasing is content work and drawing is overlay work - the old position of
/// anything that moves has to be content damage, or the canvas restores what
/// was there instead of what belongs there.
pub struct Damage {
    rects: [Rect; Damage::CAPACITY],
    count: usize,
    overlay: [Rect; Damage::CAPACITY],
    overlay_count: usize,
    everything: bool,
}

impl Damage {
    const CAPACITY: usize = 16;

    pub const fn new() -> Self {
        Self {
            rects: [Rect::NOTHING; Self::CAPACITY],
            count: 0,
            overlay: [Rect::NOTHING; Self::CAPACITY],
            overlay_count: 0,
            everything: true,
        }
    }

    /// Marks a region as needing redrawing. Overlapping regions are merged
    /// into their bounding box, which keeps the list short; if the list fills
    /// up, the whole screen is redrawn instead.
    pub fn add(&mut self, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        // Content does not cancel overlay. It looks like it should - the
        // content repaint draws the overlay too - but the overlay rectangle is
        // also how the *previous* overlay gets erased, and dropping it leaves
        // the old highlight standing everywhere the content rectangle did not
        // reach. That is a clean patch of panel inside a stale glow, which
        // reads as a grey box.
        for index in 0..self.count {
            if self.rects[index].overlaps(rect) {
                self.rects[index] = self.rects[index].union(rect);
                return;
            }
        }
        if self.count < Self::CAPACITY {
            self.rects[self.count] = rect;
            self.count += 1;
        } else {
            self.everything = true;
        }
    }

    /// Marks a region where only the layer above the cached pixels moved. The
    /// compositor repaints it from the canvas without asking the content to
    /// draw again. Never use this for a position something has left: erasing
    /// means drawing what is underneath, and only the content paint knows that.
    pub fn add_overlay(&mut self, rect: Rect) {
        if rect.is_empty() || self.everything {
            return;
        }
        // Not dropped when a content rectangle overlaps it. It looks like it
        // should be - the content repaint draws the overlay too - but only
        // inside its own region, and the rest of the overlay is then never
        // painted. With the sheen that is a hard-edged patch of glow where the
        // content region happened to fall: a strip of light with a straight
        // edge across it, floating over the panel.
        for index in 0..self.overlay_count {
            if self.overlay[index].overlaps(rect) {
                self.overlay[index] = self.overlay[index].union(rect);
                return;
            }
        }
        if self.overlay_count < Self::CAPACITY {
            self.overlay[self.overlay_count] = rect;
            self.overlay_count += 1;
        } else {
            self.everything = true;
        }
    }

    /// How many overlay regions this frame is repainting, and their area.
    pub fn overlay_count(&self) -> usize {
        if self.everything {
            0
        } else {
            self.overlay_count
        }
    }

    pub fn overlay_area(&self) -> i64 {
        if self.everything {
            return 0;
        }
        let mut total = 0i64;
        for index in 0..self.overlay_count {
            let rect = self.overlay[index];
            total += rect.w as i64 * rect.h as i64;
        }
        total
    }

    pub fn add_all(&mut self) {
        self.everything = true;
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0 && !self.everything
    }

    /// How many regions this frame is repainting. One whole-screen repaint
    /// counts as one.
    pub fn count(&self) -> usize {
        if self.everything {
            1
        } else {
            self.count
        }
    }

    /// The area being repainted, in pixels.
    pub fn area(&self) -> i64 {
        if self.everything {
            return -1;
        }
        let mut total = 0i64;
        for index in 0..self.count {
            let rect = self.rects[index];
            total += rect.w as i64 * rect.h as i64;
        }
        total
    }

    pub fn clear(&mut self) {
        self.count = 0;
        self.overlay_count = 0;
        self.everything = false;
    }

    /// The regions, in order, for a caller that wants to walk them itself.
    pub fn regions(&self, screen: Rect) -> impl Iterator<Item = Rect> + '_ {
        let everything = self.everything;
        let rects = &self.rects[..self.count];
        let count = if everything { 1 } else { rects.len() };
        (0..count).map(move |index| if everything { screen } else { rects[index] })
    }
}

/// The pointer, as the compositor draws it.
#[derive(Clone, Copy)]
pub struct Cursor {
    pub x: i32,
    pub y: i32,
    pub visible: bool,
}

impl Cursor {
    pub const HIDDEN: Cursor = Cursor {
        x: 0,
        y: 0,
        visible: false,
    };

    pub fn bounds(&self) -> Rect {
        Rect::new(self.x, self.y, 14, 20)
    }
}

/// The arrow: a closed polygon, filled white and edged dark so it reads on any
/// surface. These are the points of the classic pointer at its natural size.
const ARROW: [shape::Point; 7] = [
    shape::at(0, 0),
    shape::at(0, 15),
    shape::at(4, 11),
    shape::at(6, 18),
    shape::at(9, 17),
    shape::at(7, 10),
    shape::at(13, 10),
];

/// One window: a rectangle on the screen and the canvas it draws itself into.
///
/// The desktop is window zero and is not a special case in the list - it is the
/// window whose rectangle happens to be the whole screen. Its canvas is sized
/// to that rectangle like every other, which is the property the window work
/// needs: a window that grows allocates a canvas that grew with it, and nothing
/// above this line has to know how big the screen is.
pub struct Window {
    /// Slot zero is the desktop, and its rect is the screen. Any loop over the
    /// windows that treats slot zero like the others does something the size of
    /// the screen: a region that grows to its damage box becomes a full-screen
    /// repaint, and composing through it instead of through the list is the
    /// other half of the same mistake.
    pub rect: Rect,
    /// Where this window's frame is put together. Content is drawn here, in
    /// memory, and copied to the screen once: a framebuffer write is roughly
    /// thirty times a memory write, so every read-modify-write a window does is
    /// kept out of it.
    pub canvas: Surface,
    /// Where the canvas's (0, 0) sits on the screen. Equal to the rect's corner
    /// for a window whose canvas is exactly its rectangle; a window that needs
    /// room for a shadow carries a larger canvas and puts its origin outside
    /// its own rect.
    pub origin: (i32, i32),
    /// The shadow this window casts on whatever is under it. A window that
    /// separates itself from the surface below by brightness alone is a
    /// brighter rectangle; the shadow is what makes it a sheet. The desktop is
    /// the bottom of the stack and casts nothing, because there is nothing
    /// under it.
    pub shadow: Option<Shadow>,
    /// The corner radius the blit honours. Zero means the canvas is a plain
    /// rectangle and a damaged region is one row copy, which is what the
    /// desktop wants.
    pub radius: i32,
}

/// How many windows the compositor can hold. Fixed, like everything else below
/// the heap: the number of windows is decided at build time until a program can
/// ask for one.
pub const MAX_WINDOWS: usize = 4;

pub struct Compositor {
    backplate: Surface,
    /// The window list, bottom of the stack first. Window zero is the desktop.
    windows: [Option<Window>; MAX_WINDOWS],
    count: usize,
    /// How much of the composed frame reaches the screen, 0 to 255.
    entry: u8,
    cursor: Cursor,
    /// How much of the screen the last present actually composed, which is not
    /// the damage area: a region that touches a window grows to the window's
    /// own box, and that growth is the frame's cost.
    composed: usize,
    /// What the last present did, counted and timed by operation rather than as
    /// one number. A frame that takes 100 ms says nothing about which of these
    /// to look at; the point of the split is to be able to say "this one".
    pub stages: Stages,
    /// The clock this compositor times itself with, given by the program: the
    /// compositor has no clock of its own and must not pretend to have one.
    pub tick: Option<fn() -> u64>,
}

/// One present, split by operation.
#[derive(Clone, Copy, Default)]
pub struct Stages {
    /// Copying the backplate into the desktop's canvas, per region.
    pub backplate: u64,
    /// The glass layers' blits over the desktop.
    pub layers: u64,
    /// The desktop's own paint callback: text, panels, everything it draws.
    pub content: u64,
    /// Window surfaces onto the screen, and the desktop's canvas onto it.
    pub blit: u64,
    /// Window shadows.
    pub shadow: u64,
    /// The pointer.
    pub cursor: u64,
    /// The overlay callback and the overlay regions.
    pub overlay: u64,
    /// What the whole present cost.
    pub total: u64,
    /// Damage regions composed this frame, and the pixels they add up to.
    pub regions: usize,
    pub pixels: u64,
    /// Surface blits and the pixels they moved.
    pub blits: usize,
    pub blit_pixels: u64,
    /// What the shadows cost beyond their time, counted the way the content
    /// path counts: the pixels inside the clip the caller passed, the pixels
    /// inside the effective clip after the shadow's own bounds, the mask bytes
    /// read, and the pixels actually blended.
    pub shadow_clip: u64,
    pub shadow_examined: u64,
    pub shadow_mask_reads: u64,
    pub shadow_blended: u64,
    /// How many times a window's shadow was painted. One window painted twice
    /// a frame costs twice as much as one window painted once, and the pixel
    /// count alone cannot tell the two apart.
    pub shadow_calls: usize,
    /// Windows that have a shadow at all, so the counts above have a divisor
    /// that is not a guess.
    pub shadow_windows: usize,
}

impl Window {
    /// Everything this window's presence can change: its rectangle, and the
    /// box of the shadow it drags with it.
    pub fn damage_box(&self) -> Rect {
        match self.shadow.as_ref() {
            Some(shadow) => self.rect.union(shadow.bounds()),
            None => self.rect,
        }
    }
}

impl Compositor {
    pub fn new(backplate: Surface, canvas: Surface) -> Self {
        // The desktop's canvas is the whole screen, so its rectangle is the
        // backplate's. Every other window will be a rectangle inside that.
        let desktop = Window {
            rect: backplate.bounds(),
            canvas,
            // The desktop's canvas is the screen: no offset, no corners.
            origin: (0, 0),
            radius: 0,
            shadow: None,
        };
        let mut windows: [Option<Window>; MAX_WINDOWS] = [const { None }; MAX_WINDOWS];
        windows[0] = Some(desktop);
        Self {
            backplate,
            windows,
            count: 1,
            entry: 255,
            cursor: Cursor::HIDDEN,
            composed: 0,
            stages: Stages::default(),
            tick: None,
        }
    }

    /// Adds a window above the ones already in the list and returns its place
    /// in the stack. The bottom of the stack is drawn first, so the last window
    /// added is the one on top.
    pub fn add_window(
        &mut self,
        rect: Rect,
        canvas: Surface,
        origin: (i32, i32),
        radius: i32,
        shadow: Shadow,
    ) -> Option<usize> {
        if self.count == MAX_WINDOWS {
            return None;
        }
        let slot = self.count;
        self.windows[slot] = Some(Window {
            rect,
            canvas,
            origin,
            shadow: Some(shadow),
            radius,
        });
        self.count += 1;
        Some(slot)
    }

    /// Moves a window and rebuilds the shadow it casts. A window is placed by
    /// its rectangle; its canvas is untouched, because a window's content is
    /// drawn in its own coordinates and does not care where it is.
    pub fn place_window(&mut self, slot: usize, rect: Rect, origin: (i32, i32)) {
        let Some(window) = self.windows[slot].as_mut() else {
            return;
        };
        window.rect = rect;
        window.origin = origin;
        let shape = Shape::RoundedRect {
            rect,
            radius: window.radius,
        };
        if let Some(shadow) = window.shadow.as_mut() {
            shadow.build(&shape);
        }
    }

    /// Moves a window to the top of the stack and returns the slot it now
    /// occupies. The ones above it come down one place, which is the whole of
    /// what raising is when the stack is a list.
    pub fn raise(&mut self, slot: usize) -> usize {
        if slot == 0 || slot + 1 >= self.count {
            return slot;
        }
        let moved = self.windows[slot].take();
        for i in slot..self.count - 1 {
            self.windows[i] = self.windows[i + 1].take();
        }
        self.windows[self.count - 1] = moved;
        self.count - 1
    }

    /// Paints a window's shadow in the parts of `clip` the window itself does
    /// not cover.
    ///
    /// The window's own pixels are blitted over the shadow a moment later, so
    /// painting under it is work thrown away - and it is most of the shadow's
    /// area. The hole is the window's rectangle deflated by its corner radius,
    /// so the four corner notches, which the window does not cover, keep the
    /// shadow they should have.
    fn paint_shadow(screen: &Surface, window: &Window, shadow: &Shadow, clip: Rect) -> ShadowWork {
        let hole = window.rect.inset(window.radius);
        let hole = hole.intersect(clip);
        if hole.is_empty() {
            return shadow.paint(screen, clip);
        }
        // Four rectangles around the hole, never overlapping: the same
        // decomposition the damage list uses, for the same reason - a bounding
        // box would put the whole window back into the work.
        let pieces = [
            Rect::new(clip.x, clip.y, clip.w, hole.y - clip.y),
            Rect::new(clip.x, hole.bottom(), clip.w, clip.bottom() - hole.bottom()),
            Rect::new(clip.x, hole.y, hole.x - clip.x, hole.h),
            Rect::new(hole.right(), hole.y, clip.right() - hole.right(), hole.h),
        ];
        let mut work = ShadowWork::default();
        for piece in pieces {
            if !piece.is_empty() {
                let piece_work = shadow.paint(screen, piece);
                work.clip += piece_work.clip;
                work.examined += piece_work.examined;
                work.mask_reads += piece_work.mask_reads;
                work.blended += piece_work.blended;
            }
        }
        work
    }

    /// Puts one window's pixels on the screen for `area`, inside its corners.
    ///
    /// A window with no corners and no offset is one row copy per region, which
    /// is what the desktop is and what it was before there were windows. A
    /// window with a radius is the same copy with each row's ends pulled in by
    /// the corner's own inset, so a corner costs two square roots a row and
    /// nothing else.
    fn blit(screen: &Surface, window: &Window, area: Rect) {
        if window.radius <= 0 && window.origin == (window.rect.x, window.rect.y) {
            let source = Rect::new(
                area.x - window.origin.0,
                area.y - window.origin.1,
                area.w,
                area.h,
            );
            screen.copy_rect(area, &window.canvas, source);
            return;
        }
        // A blit may crop a rectangle. A rounded shape is not a rectangle, and
        // cropping it produces a straight edge wherever the shape curves: the
        // corner pixels of the canvas - its own antialiased fill, and anything
        // drawn on top of it - were cut off and never reached the screen, so
        // every rounded surface in the system had corners made of row ends.
        //
        // So the straight part of the row is still a copy, and the corners are
        // composited by the shape's own coverage. It is a bounded set of
        // pixels - radius squared per corner, about 2,700 for a window at 26 -
        // it happens only on damage, and the canvas stays opaque, which is what
        // keeps the interior path a plain row copy.
        let silhouette = Shape::RoundedRect {
            rect: window.rect,
            radius: window.radius,
        };
        for row in 0..area.h {
            let local_y = area.y + row - window.rect.y;
            let inset = corner_inset(local_y, window.rect.h, window.radius);
            // The silhouette comes from the window's own rectangle; the damaged
            // region only decides which part of that row's span is written. Pull
            // the span in from the region's edge instead and every region that
            // does not start at the window's edge gets a notch cut out of it.
            let left = area.x.max(window.rect.x + inset);
            let right = area.right().min(window.rect.right() - inset);
            if right > left {
                let span = Rect::new(left, area.y + row, right - left, 1);
                let source = Rect::new(
                    span.x - window.origin.0,
                    span.y - window.origin.1,
                    span.w,
                    1,
                );
                screen.copy_rect(span, &window.canvas, source);
            }
            if inset == 0 {
                continue;
            }
            // The two corner blocks of this row, blended by coverage.
            let y = area.y + row;
            for corner in [window.rect.x, window.rect.right() - inset] {
                let from = corner.max(area.x);
                let to = (corner + inset).min(area.right());
                for column in from..to {
                    let coverage = silhouette.coverage(column, y);
                    if coverage == 0 {
                        continue;
                    }
                    let below = screen.read(column, y);
                    let above = window
                        .canvas
                        .read(column - window.origin.0, y - window.origin.1);
                    let alpha = (coverage * 255 / shape::SAMPLES) as u32;
                    let alpha = above.a as u32 * alpha / 255;
                    screen.write(column, y, above.with_alpha(alpha as u8).over(below));
                }
            }
        }
    }

    /// Window zero: the desktop. The compositor's own passes compose the
    /// background into it, and a window's glass samples it rather than the
    /// screen - the screen at a window's own rectangle is the window, so a
    /// window that samples the screen samples itself.
    pub fn desktop_canvas(&self) -> Surface {
        match self.windows[0].as_ref() {
            Some(window) => window.canvas.view(),
            // Unreachable: `new` puts a window in slot zero and nothing removes
            // it. A zero-sized surface here paints nothing rather than
            // faulting, which is the failure a broken invariant deserves.
            None => self.backplate.view(),
        }
    }

    pub fn set_cursor(&mut self, cursor: Cursor) {
        self.cursor = cursor;
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    /// Composites the part of the background that never changes: the gradient
    /// and the lights in it. This is what the panels' glass is built from, so
    /// it comes first; the shadows go on after, once every panel has sampled
    /// the backdrop it is going to blur.
    /// The scene is still, and that is a decision rather than a limitation.
    /// A rebuild of the glass costs 658 ms measured on the emulator, so a
    /// backdrop that moved would cost a rebuild every frame. Everything that
    /// moves in this system moves above the glass or inside a window's canvas,
    /// never in the backdrop. Do not add a drifting gradient to this.
    pub fn build_background(&mut self, screen: &Surface, scene: &tokens::scene::Scene) {
        let _ = scene;
        glass::backdrop::paint_scene(&self.backplate, screen.bounds());
    }

    /// The scene's own block detail: the mean standard deviation of luminance
    /// in every eight-by-eight block of the backplate, over its whole area.
    ///
    /// This is the number G19 is about. Measuring it on the screen cannot work:
    /// the panels cover most of the scene, and the strips that are left are too
    /// narrow for an eight-by-eight block to see a seventy-pixel cloud. The
    /// panel's own output is expected to be two orders of magnitude lower -
    /// Apple's glass measures 0.22 to 0.45 against 32.6 in the content behind
    /// it - so a panel that showed this number would be a panel whose blur had
    /// stopped working.
    pub fn backdrop_detail(&self) -> f32 {
        let area = self.backplate.bounds();
        let mut total = 0.0f32;
        let mut blocks = 0u32;
        let mut y = area.y;
        while y + 8 <= area.bottom() {
            let mut x = area.x;
            while x + 8 <= area.right() {
                let mut sum = 0.0f32;
                let mut sum_squares = 0.0f32;
                for dy in 0..8 {
                    for dx in 0..8 {
                        let colour = self.backplate.read(x + dx, y + dy);
                        let luma = 0.2126 * colour.r as f32
                            + 0.7152 * colour.g as f32
                            + 0.0722 * colour.b as f32;
                        sum += luma;
                        sum_squares += luma * luma;
                    }
                }
                let mean = sum / 64.0;
                let variance = (sum_squares / 64.0 - mean * mean).max(0.0);
                total += libm_sqrt(variance);
                blocks += 1;
                x += 8;
            }
            y += 8;
        }
        if blocks == 0 {
            return 0.0;
        }
        total / blocks as f32
    }

    /// What is behind the panels: the surface the glass blurs and refracts.
    /// The window's backdrop: the composited frame under `rect`, downsampled by
    /// four and blurred, written into `out` (which must be a quarter of the
    /// rect). Taken from the screen after the desktop has been composited and
    /// before the window is drawn, so what a window shows through its glass is
    /// the scene, the panels, their shadows and their rims - not the wallpaper
    /// underneath the panels.
    ///
    /// The downsample and the radius are the same two the panels use, and the
    /// radius is in **output** pixels: run this radius on the small grid and
    /// the window comes out four times softer than the panel beside it, which
    /// reads as fog rather than as glass.
    /// The topmost window below `slot` that covers a screen point.
    ///
    /// A window is glass over the panels and over every window under it, and
    /// over nothing above it or itself. Sampling the desktop's canvas alone
    /// makes the top window of an overlapping pair show the panel where the
    /// lower window is standing, as if it were not there.
    fn window_below(&self, slot: usize, x: i32, y: i32) -> Option<&Window> {
        for below in (1..slot).rev() {
            let Some(window) = self.windows[below].as_ref() else {
                continue;
            };
            let rect = window.rect;
            if x >= rect.x && x < rect.right() && y >= rect.y && y < rect.bottom() {
                return Some(window);
            }
        }
        None
    }

    /// Lays the windows below `slot` over `target`, whose own (0, 0) sits at
    /// `origin` on the screen. The band's backdrop is the sharp frame under a
    /// window, and the frame under a window includes the windows beneath it.
    pub fn stamp_below(&self, slot: usize, target: &Surface, origin: (i32, i32)) {
        for below in 1..slot {
            let Some(window) = self.windows[below].as_ref() else {
                continue;
            };
            let rect = window.rect;
            let area = target.bounds().intersect(Rect::new(
                rect.x - origin.0,
                rect.y - origin.1,
                rect.w,
                rect.h,
            ));
            if area.is_empty() {
                continue;
            }
            let source = Rect::new(
                area.x + origin.0 - window.origin.0,
                area.y + origin.1 - window.origin.1,
                area.w,
                area.h,
            );
            target.copy_rect(area, &window.canvas, source);
        }
    }

    pub fn window_backdrop(&self, slot: usize, screen: &Surface, rect: Rect, out: &Surface) {
        const DOWN: i32 = 4;
        const RADIUS: i32 = 2;
        let small_w = out.width as i32;
        let small_h = out.height as i32;
        if small_w == 0 || small_h == 0 {
            return;
        }
        let mut column = [0u32; 256];
        // Down: a box average of each four by four, so the blur starts from
        // what the eye sees rather than from one sample in sixteen.
        for sy in 0..small_h {
            for sx in 0..small_w {
                let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                for dy in 0..DOWN {
                    for dx in 0..DOWN {
                        let x = rect.x + sx * DOWN + dx;
                        let y = rect.y + sy * DOWN + dy;
                        let c = match self.window_below(slot, x, y) {
                            Some(window) => {
                                window.canvas.read(x - window.origin.0, y - window.origin.1)
                            }
                            None => screen.read(x, y),
                        };
                        r += c.r as u32;
                        g += c.g as u32;
                        b += c.b as u32;
                    }
                }
                let n = (DOWN * DOWN) as u32;
                out.write(
                    sx,
                    sy,
                    Color::rgba((r / n) as u8, (g / n) as u8, (b / n) as u8, 255),
                );
            }
        }
        // Blur: three box passes, which is a gaussian to the eye and needs one
        // row buffer rather than a second surface.
        let pack = |r: u32, g: u32, b: u32| (r << 16) | (g << 8) | b;
        for _ in 0..3 {
            for sy in 0..small_h {
                for sx in 0..small_w {
                    let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
                    for k in -RADIUS..=RADIUS {
                        let x = (sx + k).clamp(0, small_w - 1);
                        let c = out.read(x, sy);
                        r += c.r as u32;
                        g += c.g as u32;
                        b += c.b as u32;
                        n += 1;
                    }
                    column[sx as usize] = pack(r / n, g / n, b / n);
                }
                for sx in 0..small_w {
                    let v = column[sx as usize];
                    out.write(
                        sx,
                        sy,
                        Color::rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255),
                    );
                }
            }
            for sx in 0..small_w {
                for sy in 0..small_h {
                    let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
                    for k in -RADIUS..=RADIUS {
                        let y = (sy + k).clamp(0, small_h - 1);
                        let c = out.read(sx, y);
                        r += c.r as u32;
                        g += c.g as u32;
                        b += c.b as u32;
                        n += 1;
                    }
                    column[sy as usize] = pack(r / n, g / n, b / n);
                }
                for sy in 0..small_h {
                    let v = column[sy as usize];
                    out.write(
                        sx,
                        sy,
                        Color::rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255),
                    );
                }
            }
        }
    }

    pub fn backdrop(&self) -> &Surface {
        &self.backplate
    }

    /// Draws the shadow under every panel, on top of the background and under
    /// the panels themselves.
    pub fn paint_shadows(&mut self, panels: &[&Glass]) {
        let area = self.backplate.bounds();
        for glass in panels {
            glass.paint_shadow(&self.backplate, area);
        }
    }

    /// Repaints every damaged region, then forgets them.
    /// Two loops, and they must paint the same things in the same order. The
    /// first is content; the second is a region where only the layer above
    /// moved - the cursor - and it restores pixels instead of painting them.
    /// A thing painted in one loop and not the other will be erased by the
    /// half that does not know about it.
    pub fn present(
        &mut self,
        screen: &Surface,
        damage: &mut Damage,
        layers: &[&Glass],
        content: &mut dyn FnMut(&Surface, Rect),
        overlay: &mut dyn FnMut(&Surface, Rect),
    ) {
        self.composed = 0;
        let mut st = Stages::default();
        self.stages = st;
        if damage.is_empty() {
            return;
        }
        let clock = self.tick;
        let now = || match clock {
            Some(read) => read(),
            None => 0,
        };
        let frame = now();
        let bounds = screen.bounds();
        // Bottom of the stack first, so the window on top is painted last. The
        // desktop is slot zero and takes the same road as any other window: it
        // composes into its own canvas, and what is different about it is that
        // its canvas is the size of the screen.
        for region in damage.regions(bounds) {
            let mut whole = region.intersect(bounds);
            if whole.is_empty() {
                continue;
            }
            let pixels = (whole.w.max(0) * whole.h.max(0)) as u64;
            self.composed += pixels as usize;
            st.regions += 1;
            st.pixels += pixels;
            if let Some(root) = self.windows[0].as_ref() {
                let canvas = root.canvas.view();
                let t = now();
                canvas.copy_rect(whole, &self.backplate, whole);
                st.backplate += now() - t;
                let t = now();
                let view = canvas.view();
                for layer in layers {
                    layer.blit(&view, whole);
                }
                st.layers += now() - t;
                let t = now();
                content(&view, whole);
                st.content += now() - t;
            }
            // When the desktop's canvas is the screen, the pixels are already
            // where they are scanned out and this copy would be a buffer onto
            // itself. The compose above did the work in place.
            if let Some(root) = self.windows[0].as_ref() {
                if !screen.shares_memory_with(&root.canvas) {
                    let t = now();
                    Self::blit(screen, root, whole);
                    st.blit += now() - t;
                    st.blits += 1;
                    st.blit_pixels += pixels;
                }
            }
            let t = now();
            overlay(screen, whole);
            st.overlay += now() - t;
            // Then every window above it, in stack order. Two rectangles, said
            // out loud: a window's canvas is read from its own (0, 0) and
            // written where the window sits on the screen. The desktop needs
            // no translation because its canvas and the screen share an
            // origin, which is why this only showed up at the second window.
            for slot in 1..self.count {
                let Some(window) = self.windows[slot].as_ref() else {
                    continue;
                };
                let area = whole.intersect(window.rect);
                // The shadow is painted on the screen, not in the window's
                // canvas: it falls outside the window, on what is under it.
                // Then the window covers the part of it that is its own.
                if let Some(shadow) = window.shadow.as_ref() {
                    let t = now();
                    let work = Self::paint_shadow(screen, window, shadow, whole);
                    st.shadow_calls += 1;
                    st.shadow_clip += work.clip;
                    st.shadow_examined += work.examined;
                    st.shadow_mask_reads += work.mask_reads;
                    st.shadow_blended += work.blended;
                    st.shadow += now() - t;
                }
                if area.is_empty() {
                    continue;
                }
                let t = now();
                Self::blit(screen, window, area);
                st.blit += now() - t;
                st.blits += 1;
                st.blit_pixels += (area.w.max(0) * area.h.max(0)) as u64;
            }
            // The cursor is above the whole stack rather than above the
            // desktop, and it is drawn on the screen, never into a canvas.
            let t = now();
            self.draw_cursor(screen, whole);
            st.cursor += now() - t;
        }
        // Then the regions where only the layer above moved: the same cached
        // pixels, no content paint. The pixels come from the root's canvas,
        // which is where the frame under the overlay was composed.
        let canvas = self.desktop_canvas();
        for index in 0..damage.overlay_count {
            let whole = damage.overlay[index].intersect(bounds);
            if whole.is_empty() {
                continue;
            }
            let pixels = (whole.w.max(0) * whole.h.max(0)) as u64;
            st.regions += 1;
            st.pixels += pixels;
            // A restore from a layer is not a restore of the screen. This copy
            // comes from the root's canvas, which holds the desktop's own
            // pixels and none of what is painted above them - so everything
            // above has to be put back by hand, in the same order as the
            // content loop, or this loop silently removes it.
            let t = now();
            screen.copy_rect(whole, &canvas, whole);
            st.blit += now() - t;
            st.blits += 1;
            st.blit_pixels += pixels;
            // The desktop's overlay goes on before the windows, for the same
            // reason as above.
            let t = now();
            overlay(screen, whole);
            st.overlay += now() - t;
            // The windows above the desktop are put back over it: a region
            // whose only damage is the overlay still has to show the window
            // that covers it, or the desktop reappears underneath.
            for slot in 1..self.count {
                let Some(window) = self.windows[slot].as_ref() else {
                    continue;
                };
                let area = whole.intersect(window.rect);
                // The shadow again, for the same reason the window is put back:
                // this path restores pixels from the root's canvas, and the
                // root's canvas never had the window's shadow on it. Restoring
                // from a layer is what erased the shadow under every cursor
                // move.
                if let Some(shadow) = window.shadow.as_ref() {
                    let t = now();
                    let work = Self::paint_shadow(screen, window, shadow, whole);
                    st.shadow_calls += 1;
                    st.shadow_clip += work.clip;
                    st.shadow_examined += work.examined;
                    st.shadow_mask_reads += work.mask_reads;
                    st.shadow_blended += work.blended;
                    st.shadow += now() - t;
                }
                if area.is_empty() {
                    continue;
                }
                let t = now();
                Self::blit(screen, window, area);
                st.blit += now() - t;
                st.blits += 1;
                st.blit_pixels += (area.w.max(0) * area.h.max(0)) as u64;
            }
            let t = now();
            self.draw_cursor(screen, whole);
            st.cursor += now() - t;
        }
        st.total = now() - frame;
        self.stages = st;
        damage.clear();
    }

    /// Puts the composed frame on the screen at the current entry level.
    ///
    /// The frame is already in the canvas, so this is one pass: read a pixel,
    /// scale it, write it out. Nothing is composed again, and the canvas is
    /// left alone, so a fade cannot decay the frame it is fading in.
    pub fn fade_to(&self, screen: &Surface) {
        let level = self.entry as u32;
        // Every window, in the same order the frame is composed in, so a fade
        // cannot show the desktop through the window that sits on top of it.
        for slot in 0..self.count {
            let Some(window) = self.windows[slot].as_ref() else {
                continue;
            };
            let canvas = window.canvas.view();
            let bounds = window.rect.intersect(screen.bounds());
            for y in bounds.y..bounds.bottom() {
                let local_y = y - window.rect.y;
                let inset = corner_inset(local_y, window.rect.h, window.radius);
                for x in (bounds.x.max(window.rect.x + inset))
                    ..(bounds.right().min(window.rect.right() - inset))
                {
                    // The canvas is read in its own coordinates; the window's
                    // position is the destination's, not the source's.
                    let color = canvas.read(x - window.origin.0, y - window.origin.1);
                    screen.write(
                        x,
                        y,
                        Color::rgb(
                            (color.r as u32 * level / 255) as u8,
                            (color.g as u32 * level / 255) as u8,
                            (color.b as u32 * level / 255) as u8,
                        ),
                    );
                }
            }
        }
    }

    /// The pixels the last present composed, after every region grew to the
    /// windows it touched.
    pub fn composed_area(&self) -> usize {
        self.composed
    }

    pub fn entry_level(&self) -> u8 {
        self.entry
    }

    pub fn set_entry(&mut self, level: u8) {
        self.entry = level;
    }

    /// Draws the pointer, if it reaches into `clip`.
    pub fn draw_cursor(&self, screen: &Surface, clip: Rect) {
        if !self.cursor.visible {
            return;
        }
        let area = Rect::new(self.cursor.x, self.cursor.y, 14, 20);
        if !area.overlaps(clip) {
            return;
        }
        // The arrow's points are its own: shift them to where the pointer is
        // and draw the polygon in place, so nothing has to be stored between
        // frames.
        let mut points = ARROW;
        for point in points.iter_mut() {
            point.x += self.cursor.x;
            point.y += self.cursor.y;
        }
        let arrow = Shape::Path(&points);
        arrow.fill(screen, color::CURSOR_FILL, clip);
        arrow.stroke(screen, stroke::HAIRLINE + 1, color::CURSOR_EDGE, clip);
    }
}

/// How far into a rounded rectangle's row the corner reaches.
///
/// `y` is the row measured from the shape's top, `height` the shape's height.
/// Rows in the straight middle have no inset; the corner rows are pulled in by
/// the circle's own width at that height, which is the only place a window's
/// canvas needs arithmetic to become a shape.
/// Square root without std: the desktop is no_std, and a block's variance is
/// the only place it needs one.
fn libm_sqrt(value: f32) -> f32 {
    if value <= 0.0 {
        return 0.0;
    }
    let mut guess = value;
    let mut step = 0;
    while step < 24 {
        guess = 0.5 * (guess + value / guess);
        step += 1;
    }
    guess
}

fn corner_inset(y: i32, height: i32, radius: i32) -> i32 {
    if radius <= 0 || y < 0 || y >= height {
        return 0;
    }
    let from_top = y;
    let from_bottom = height - 1 - y;
    let depth = from_top.min(from_bottom);
    if depth >= radius {
        return 0;
    }
    let dy = radius - depth;
    let remaining = radius * radius - dy * dy;
    let reach = kit::shape::isqrt(remaining.max(0) as i64) as i32;
    radius - reach
}
