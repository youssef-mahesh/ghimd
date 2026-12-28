//! A card: a raised surface that groups things that belong together.

use ty::text::FaceOf;
use crate::component::{surface_color, State};
use gfx::Draw;
use gfx::shape::Shape;
use gfx::surface::{Rect, Surface};
use tokens::tokens::{color, radius, stroke};

pub struct Card;

impl Card {
    pub fn paint(&self, target: &Surface, rect: Rect, state: State, clip: Rect) {
        let shape = Shape::squircle(rect, radius::LG);
        shape.fill(target, surface_color(state), clip);
        shape.stroke(target, stroke::HAIRLINE, color::HAIRLINE, clip);
        if state.focus > 0.0 {
            shape.stroke(
                target,
                stroke::FOCUS,
                color::FOCUS_RING.with_alpha((state.focus * 200.0) as u8),
                clip,
            );
        }
    }
}
