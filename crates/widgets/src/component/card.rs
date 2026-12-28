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
        // A card at rest draws nothing. A surface may not contain another
        // surface with its own rim: three filled rectangles inside a panel are
        // three frames inside a frame, which is the thing that has been
        // rejected at every level tonight. What groups these things is space
        // and alignment; the card's only drawing is its state, and even then it
        // is a lightness step with no rim.
        if state.hover > 0.0 || state.press > 0.0 {
            shape.fill(target, surface_color(state), clip);
        }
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
