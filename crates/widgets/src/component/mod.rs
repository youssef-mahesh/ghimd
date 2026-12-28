//! The component kit: the pieces a screen is built from.
//!
//! Every component takes a rectangle, a [`State`], and a clip region, and
//! draws only from [`crate::tokens`] and [`crate::shape`]. No component
//! hardcodes a colour, a radius or a duration, and no component keeps state of
//! its own: the shell owns the state, the component is a pure painter. That is
//! what lets the gallery render every component in every state with no
//! interaction at all, and what lets the desktop animate a state change
//! without the component knowing that anything moved.
//!
//! The states are the same five everywhere: default, hover, pressed, focused
//! and disabled. Hover, press and focus arrive as amounts (0.0 to 1.0) rather
//! than booleans, so a shell can ease between them; the gallery just passes 0
//! or 1.

pub mod button;
pub mod card;
pub mod field;
pub mod list_row;
pub mod rail_item;
pub mod slider;
pub mod toggle;
pub mod window_frame;

pub use button::{Button, ButtonVariant};
pub use card::Card;
pub use field::Field;
pub use list_row::ListRow;
pub use rail_item::RailItem;
pub use slider::Slider;
pub use toggle::Toggle;
pub use window_frame::{Titlebar, WindowFrame};

use ty::text::FaceOf;
use gfx::Draw;
use gfx::blend::Blend;
use gfx::blend::Color;

/// How a component looks right now. The three amounts are 0..=1 so a caller
/// can ease into a state instead of snapping.
#[derive(Clone, Copy)]
pub struct State {
    pub hover: f32,
    pub press: f32,
    pub focus: f32,
    pub disabled: bool,
}

impl State {
    pub const DEFAULT: State = State {
        hover: 0.0,
        press: 0.0,
        focus: 0.0,
        disabled: false,
    };
    pub const HOVER: State = State {
        hover: 1.0,
        press: 0.0,
        focus: 0.0,
        disabled: false,
    };
    pub const PRESSED: State = State {
        hover: 1.0,
        press: 1.0,
        focus: 0.0,
        disabled: false,
    };
    pub const FOCUSED: State = State {
        hover: 0.0,
        press: 0.0,
        focus: 1.0,
        disabled: false,
    };
    pub const HOVER_FOCUSED: State = State {
        hover: 1.0,
        press: 0.0,
        focus: 1.0,
        disabled: false,
    };
    pub const DISABLED: State = State {
        hover: 0.0,
        press: 0.0,
        focus: 0.0,
        disabled: true,
    };

    /// The five states, in the order the gallery shows them.
    pub const GALLERY: [State; 5] = [
        State::DEFAULT,
        State::HOVER,
        State::PRESSED,
        State::FOCUSED,
        State::DISABLED,
    ];

    pub const NAMES: [&'static str; 5] = ["default", "hover", "pressed", "focused", "disabled"];

    pub fn from_flags(hover: bool, press: bool, focus: bool, disabled: bool) -> State {
        State {
            hover: if hover { 1.0 } else { 0.0 },
            press: if press { 1.0 } else { 0.0 },
            focus: if focus { 1.0 } else { 0.0 },
            disabled,
        }
    }
}

/// Mixes `target` into `base` by `amount` (0..=1), in linear light, because
/// that is where every blend in this system happens.
pub fn blend(base: Color, target: Color, amount: f32) -> Color {
    if amount <= 0.0 {
        return base;
    }
    base.lerp(target, (amount.clamp(0.0, 1.0) * 255.0) as u8)
}

/// A component's surface colour for its state: the raised white used by cards,
/// rows, fields and secondary buttons.
pub fn surface_color(state: State) -> Color {
    use tokens::tokens::color;
    let base = blend(color::RAISED, color::RAISED_HOVER, state.hover);
    blend(base, color::RAISED_PRESSED, state.press)
}
