//! A toggle: a switch that is either on or off, and says so by where its knob
//! is rather than by colour alone.

use ty::text::FaceOf;
use crate::component::{blend, State};
use gfx::Draw;
use gfx::shape::Shape;
use gfx::surface::{Rect, Surface};
use tokens::tokens::{color, stroke};

pub struct Toggle {
    pub on: bool,
}

impl Toggle {
    pub const WIDTH: i32 = 44;
    pub const HEIGHT: i32 = 26;

    pub fn paint(&self, target: &Surface, rect: Rect, state: State, clip: Rect) {
        let track = Shape::Pill { rect };
        let track_color = if state.disabled {
            color::RAISED
        } else if self.on {
            color::ACCENT
        } else {
            blend(color::RAISED, color::RAISED_HOVER, state.hover)
        };
        track.fill(target, track_color, clip);
        if !self.on {
            track.stroke(target, stroke::HAIRLINE, color::HAIRLINE, clip);
        }

        // The knob: a circle that sits at one end or the other.
        let inset = 3;
        let radius_px = rect.h / 2 - inset;
        let center_y = rect.y + rect.h / 2;
        let center_x = if self.on {
            rect.right() - inset - radius_px
        } else {
            rect.x + inset + radius_px
        };
        Shape::Circle {
            center_x,
            center_y,
            radius: radius_px,
        }
        .fill(
            target,
            if state.disabled {
                color::TEXT_DISABLED
            } else {
                color::TEXT_PRIMARY
            },
            clip,
        );

        if state.focus > 0.0 {
            track.stroke(
                target,
                stroke::FOCUS,
                color::FOCUS_RING.with_alpha((state.focus * 200.0) as u8),
                clip,
            );
        }
    }
}
