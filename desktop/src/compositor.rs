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

use glass::backdrop::Backdrop;
use gfx::blend::Color;
use glass::glass::Glass;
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
        for index in 0..self.count {
            if self.rects[index].overlaps(rect) {
                return;
            }
        }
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

pub struct Compositor {
    backplate: Surface,
    /// Where a frame is put together. Content is drawn here, in memory, and
    /// then copied to the screen once: a framebuffer write is roughly thirty
    /// times a memory write, so every read-modify-write the panels do is kept
    /// out of it.
    canvas: Surface,
    /// How much of the composed frame reaches the screen, 0 to 255.
    entry: u8,
    cursor: Cursor,
}

impl Compositor {
    pub fn new(backplate: Surface, canvas: Surface) -> Self {
        Self {
            backplate,
            canvas,
            entry: 255,
            cursor: Cursor::HIDDEN,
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
    pub fn build_background(&mut self, screen: &Surface, scene: &tokens::scene::Scene) {
        scene.paint(&self.backplate, screen.bounds());
    }

    /// What is behind the panels: the surface the glass blurs and refracts.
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
    pub fn present(
        &mut self,
        screen: &Surface,
        damage: &mut Damage,
        layers: &[&Glass],
        content: &mut dyn FnMut(&Surface, Rect),
        overlay: &mut dyn FnMut(&Surface, Rect),
    ) {
        if damage.is_empty() {
            return;
        }
        let bounds = screen.bounds();
        // Content first: it is the expensive pass, and it draws the overlay too.
        for region in damage.regions(bounds) {
            let area = region.intersect(bounds);
            if area.is_empty() {
                continue;
            }
            self.canvas.copy_rect(area, &self.backplate, area);
            let view = self.canvas.view();
            for layer in layers {
                layer.blit(&view, area);
            }
            content(&view, area);
            screen.copy_rect(area, &self.canvas, area);
            // The overlay and the cursor are drawn on the screen, never into
            // the canvas: the canvas is the frame without them, which is what
            // makes an overlay-only repaint possible. If they went into the
            // canvas, a region repainted from it would keep the old highlight.
            overlay(screen, area);
            self.draw_cursor(screen, area);
        }
        // Then the regions where only the layer above moved: the same cached
        // pixels, no content paint.
        for index in 0..damage.overlay_count {
            let area = damage.overlay[index].intersect(bounds);
            if area.is_empty() {
                continue;
            }
            screen.copy_rect(area, &self.canvas, area);
            overlay(screen, area);
            self.draw_cursor(screen, area);
        }
        damage.clear();
    }

    /// Puts the composed frame on the screen at the current entry level.
    ///
    /// The frame is already in the canvas, so this is one pass: read a pixel,
    /// scale it, write it out. Nothing is composed again, and the canvas is
    /// left alone, so a fade cannot decay the frame it is fading in.
    pub fn fade_to(&self, screen: &Surface) {
        let bounds = screen.bounds();
        let level = self.entry as u32;
        for y in bounds.y..bounds.bottom() {
            for x in bounds.x..bounds.right() {
                let color = self.canvas.read(x, y);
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
