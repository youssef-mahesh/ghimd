//! A rail item: one square in the left rail, with its icon.

use ty::text::FaceOf;
use crate::component::{surface_color, State};
use crate::icons::Icon;
use gfx::Draw;
use gfx::shape::Shape;
use gfx::surface::{Rect, Surface};
use tokens::tokens::{color, radius, stroke};

pub struct RailItem {
    pub icon: Icon,
    pub selected: bool,
}

impl RailItem {
    pub fn paint(&self, target: &Surface, rect: Rect, state: State, clip: Rect) {
        // The tile is only ever a hover surface. A selected icon is filled in
        // its own silhouette instead, so nothing is drawn twice.
        // Selection is a lightness step, like a selected row: no box, no rim,
        // no accent. Hover is the same step a shade lighter still.
        // A 48 px rail has no room for a band that is not a tile, so selection
        // is carried by the icon's own colour: primary for the current view,
        // secondary for the rest, and no fill at all.
        if state.hover > 0.0 || state.press > 0.0 {
            Shape::squircle(rect, radius::MD).fill(target, surface_color(state), clip);
        }
        if state.focus > 0.0 {
            Shape::squircle(rect, radius::MD).stroke(
                target,
                stroke::FOCUS,
                color::FOCUS_RING.with_alpha((state.focus * 255.0) as u8),
                clip,
            );
        }

        let icon_box = Rect::new(rect.x + (rect.w - 20) / 2, rect.y + (rect.h - 20) / 2, 20, 20);
        let icon_color = if state.disabled {
            color::TEXT_DISABLED
        } else if self.selected {
            color::TEXT_PRIMARY
        } else {
            color::TEXT_SECONDARY
        };
        self.icon.paint(target, icon_box, icon_color, self.selected, clip);
    }
}
