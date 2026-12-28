//! A field: somewhere to type. It draws its own caret, because a caret is a
//! piece of the field's furniture, not a separate thing.

use ty::text::FaceOf;
use crate::component::{surface_color, State};
use gfx::Draw;
use gfx::shape::Shape;
use gfx::surface::{Rect, Surface};
use ty::text;
use tokens::tokens::{color, radius, space, stroke, typography};

pub struct Field<'a> {
    pub text: &'a str,
    pub placeholder: &'a str,
    /// Whether the caret is in its visible half of the blink.
    pub caret_on: bool,
}

impl<'a> Field<'a> {
    pub const HEIGHT: i32 = 40;

    pub fn paint(&self, target: &Surface, rect: Rect, state: State, clip: Rect) {
        let shape = Shape::squircle(rect, radius::MD);
        shape.fill(target, surface_color(state), clip);
        shape.stroke(
            target,
            stroke::HAIRLINE,
            if state.focus > 0.5 {
                color::HAIRLINE_STRONG
            } else {
                color::HAIRLINE
            },
            clip,
        );

        let baseline = text::baseline_in(rect, typography::BODY);
        let text_x = rect.x + space::MD;

        if self.text.is_empty() {
            text::draw(
                target,
                text_x,
                baseline,
                self.placeholder,
                typography::BODY,
                color::TEXT_TERTIARY,
                clip,
            );
        } else {
            text::draw(
                target,
                text_x,
                baseline,
                self.text,
                typography::BODY,
                color::TEXT_PRIMARY,
                clip,
            );
        }

        if state.focus > 0.0 && self.caret_on {
            let caret_x = text_x + text::width(self.text, typography::BODY) + 1;
            let height = typography::BODY.line_height() - 2;
            Shape::RoundedRect {
                rect: Rect::new(caret_x, baseline - typography::BODY.ascent() + 1, 2, height),
                radius: 1,
            }
            .fill(target, color::ACCENT.with_alpha((state.focus * 255.0) as u8), clip);
        }
    }
}
