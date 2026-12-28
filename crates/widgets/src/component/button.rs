//! A button: a label on a surface that answers the pointer.

use ty::text::FaceOf;
use gfx::Draw;
use gfx::blend::Color;
use crate::component::{blend, surface_color, State};
use gfx::shape::Shape;
use gfx::surface::{Rect, Surface};
use ty::text;
use tokens::tokens::{color, radius, space, stroke, typography};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    /// The one action that matters on the screen.
    Primary,
    /// Everything else that can be pressed.
    Secondary,
    /// A button that is only visible when you are on it.
    Ghost,
}

pub struct Button<'a> {
    pub label: &'a str,
    pub variant: ButtonVariant,
}

impl<'a> Button<'a> {
    pub const HEIGHT: i32 = 36;

    pub const fn primary(label: &'a str) -> Self {
        Self {
            label,
            variant: ButtonVariant::Primary,
        }
    }

    pub const fn secondary(label: &'a str) -> Self {
        Self {
            label,
            variant: ButtonVariant::Secondary,
        }
    }

    pub const fn ghost(label: &'a str) -> Self {
        Self {
            label,
            variant: ButtonVariant::Ghost,
        }
    }

    pub fn width(&self) -> i32 {
        text::width(self.label, typography::BODY) + 2 * space::LG
    }

    pub fn paint(&self, target: &Surface, rect: Rect, state: State, clip: Rect) {
        let shape = Shape::squircle(rect, radius::MD);

        match self.variant {
            ButtonVariant::Primary => {
                let base = blend(
                    color::ACCENT,
                    Color::rgb(0xff, 0xff, 0xff),
                    state.hover * 0.10,
                );
                let fill = blend(base, Color::BLACK, state.press * 0.18);
                if state.disabled {
                    shape.fill(target, color::RAISED, clip);
                } else {
                    shape.fill(target, fill, clip);
                }
            }
            ButtonVariant::Secondary => {
                shape.fill(target, surface_color(state), clip);
                shape.stroke(target, stroke::HAIRLINE, color::HAIRLINE, clip);
            }
            ButtonVariant::Ghost => {
                if state.hover > 0.0 {
                    shape.fill(target, surface_color(state), clip);
                }
            }
        }

        let label_color = match self.variant {
            ButtonVariant::Primary if !state.disabled => color::TEXT_ON_ACCENT,
            _ if state.disabled => color::TEXT_DISABLED,
            _ => color::TEXT_PRIMARY,
        };
        text::draw_centered(
            target,
            rect.x + rect.w / 2,
            text::baseline_in(rect, typography::BODY),
            self.label,
            typography::BODY,
            label_color,
            clip,
        );

        if state.focus > 0.0 {
            Shape::squircle(rect.inset(-stroke::FOCUS), radius::MD + stroke::FOCUS).stroke(
                target,
                stroke::FOCUS,
                color::FOCUS_RING.with_alpha((state.focus * 255.0) as u8),
                clip,
            );
        }
    }
}
