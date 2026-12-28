//! The tokens: every colour, spacing step, radius, blur, shadow, duration and
//! curve the system is allowed to use, plus the theme that overrides them and
//! the scene the desktop sits in.
//!
//! This crate is data. It has no dependencies, it draws nothing, and it knows
//! about nothing above it: a colour here is a value, not a pixel. Everything
//! that renders - the rasteriser, the glass, the type, the widgets - sits
//! above it and reads it.

#![no_std]

pub mod curve;
pub mod scene;
pub mod text;
pub mod theme;
pub mod tokens;

// A colour is an ABI value: it is what a pixel holds. The palette is here.
pub mod color {
    pub use abi::color::*;
}

pub use abi::color::Color;
pub use curve::Curve;
pub use scene::{Ridge, Scene};
pub use text::Style;
