//! The rasteriser: pixels, surfaces, blending, the sRGB transfer, the shape
//! field and the stroke that follows it.
//!
//! Everything here turns a value into pixels and nothing else. It knows the
//! tokens crate for its numbers and its colours, and it knows nothing above
//! itself: no glass, no type, no widgets, no desktop, no kernel.

#![no_std]

pub mod blend;
pub mod draw;
// The number formatting a kernel needs is in the ABI: a kernel has no `format!`
// and no heap, and it should not have to link the rasteriser to print a number.
// Re-exported here so every path above still resolves.
pub mod fmt {
    pub use abi::fmt::*;
}
pub mod shape;
// The surface is the ABI's: gfx draws on it rather than owning it.
pub mod surface {
    pub use abi::surface::*;
}

pub use blend::{Blend, Color};
pub use draw::Draw;
pub use abi::surface::{PixelFormat, Rect, Surface};
