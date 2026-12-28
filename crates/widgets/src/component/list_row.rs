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
        // The row draws no background at all. A highlighted row is a
        // full-bleed band painted by the surface it belongs to, across that
        // surface's own width: a rounded highlight inside a panel is a card
        // inside a card, which is the thing that keeps coming back one level
        // down, and a band inset to the content edge reads as a bar floating in
        // the panel rather than as a row of it.
        let _ = (&shape, &self.selected);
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
