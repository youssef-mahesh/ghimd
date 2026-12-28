//! A list row: one thing in a list, with what it is and what it is doing.

use ty::text::FaceOf;
use crate::component::{surface_color, State};
use crate::icons::Icon;
use gfx::Draw;
use gfx::shape::Shape;
use gfx::surface::{Rect, Surface};
use ty::text;
use tokens::tokens::{color, radius, space, typography};

pub struct ListRow<'a> {
    pub title: &'a str,
    pub detail: &'a str,
    /// A leading icon, if the row has one.
    pub icon: Option<Icon>,
    /// Draws the row as the current one.
    pub selected: bool,
}

impl<'a> ListRow<'a> {
    pub const HEIGHT: i32 = 44;

    pub const fn new(title: &'a str, detail: &'a str) -> Self {
        Self {
            title,
            detail,
            icon: None,
            selected: false,
        }
    }

    pub fn paint(&self, target: &Surface, rect: Rect, state: State, clip: Rect) {
        let shape = Shape::squircle(rect, radius::SM);
        // Selection is a lightness step across the row, not a filled rectangle:
        // no rounded box, no rim, no accent. The row is the same surface it was,
        // one step lighter, which is what "this one" looks like without drawing
        // a second surface inside the first.
        if self.selected {
            // A full-bleed band with square ends and a small step, not a card:
            // a rounded highlight with a rim reads as a surface inside a
            // surface, which is the thing that keeps coming back one level
            // down. Twelve levels of lightness says "this line" without saying
            // "this box".
            target.fill_rect(rect, color::SELECTION);
        }
        if state.hover > 0.0 || state.press > 0.0 {
            shape.fill(target, surface_color(state), clip);
        }
        if state.focus > 0.0 {
            shape.stroke(
                target,
                tokens::tokens::stroke::FOCUS,
                color::FOCUS_RING.with_alpha((state.focus * 200.0) as u8),
                clip,
            );
        }

        let baseline = text::baseline_in(rect, typography::BODY);
        let mut text_x = rect.x + space::MD;

        if let Some(icon) = self.icon {
            let icon_box = Rect::new(
                rect.x + space::MD,
                rect.y + (rect.h - 20) / 2,
                20,
                20,
            );
            icon.paint(
                target,
                icon_box,
                if self.selected {
                    color::ACCENT
                } else {
                    color::TEXT_SECONDARY
                },
                false,
                clip,
            );
            text_x = icon_box.right() + space::MD;
        }

        text::draw(
            target,
            text_x,
            baseline,
            self.title,
            typography::BODY,
            if state.disabled {
                color::TEXT_DISABLED
            } else if self.selected {
                color::TEXT_PRIMARY
            } else {
                color::TEXT_PRIMARY
            },
            clip,
        );

        if !self.detail.is_empty() {
            text::draw_right(
                target,
                rect.right() - space::MD,
                text::baseline_in(rect, typography::MICRO),
                self.detail,
                typography::MICRO,
                color::TEXT_TERTIARY,
                clip,
            );
        }
    }
}
