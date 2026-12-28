//! A slider: a value you can see and drag, drawn as a filled track and a knob.

use ty::text::FaceOf;
use crate::component::State;
use gfx::Draw;
use gfx::shape::Shape;
use gfx::surface::{Rect, Surface};
use tokens::tokens::{color, stroke};

pub struct Slider {
    /// 0..=255, so the value is the same width as a colour channel and needs
    /// no conversion at the edge.
    pub value: u8,
}

impl Slider {
    pub const HEIGHT: i32 = 26;
    const TRACK: i32 = 4;
    const KNOB: i32 = 8;

    /// Where the knob's centre sits for `value` inside `rect`.
    pub fn knob_x(rect: Rect, value: u8) -> i32 {
        let travel = (rect.w - 2 * Self::KNOB).max(1);
        rect.x + Self::KNOB + travel * value as i32 / 255
    }

    /// The value a pointer at `x` means.
    pub fn value_at(rect: Rect, x: i32) -> u8 {
        let travel = (rect.w - 2 * Self::KNOB).max(1);
        let offset = (x - rect.x - Self::KNOB).clamp(0, travel);
        (offset * 255 / travel) as u8
    }

    pub fn paint(&self, target: &Surface, rect: Rect, state: State, clip: Rect) {
        let center_y = rect.y + rect.h / 2;
        let track = Rect::new(rect.x, center_y - Self::TRACK / 2, rect.w, Self::TRACK);
        Shape::Pill { rect: track }.fill(target, color::RAISED_HOVER, clip);

        let knob_x = Self::knob_x(rect, self.value);
        let filled = Rect::new(rect.x, track.y, knob_x - rect.x, track.h);
        Shape::Pill { rect: filled }.fill(
            target,
            if state.disabled {
                color::TEXT_DISABLED
            } else {
                color::ACCENT
            },
            clip,
        );

        let radius = Self::KNOB + (state.hover * 1.5) as i32;
        Shape::Circle {
            center_x: knob_x,
            center_y,
            radius,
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
            Shape::Circle {
                center_x: knob_x,
                center_y,
                radius: radius + 3,
            }
            .stroke(
                target,
                stroke::FOCUS,
                color::FOCUS_RING.with_alpha((state.focus * 200.0) as u8),
                clip,
            );
        }
    }
}
