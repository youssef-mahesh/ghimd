//! The glass: refraction, blur, the bevel, the shadow and the scene behind it.
//!
//! A panel is a sheet of glass over the place behind it, so this crate is the
//! part that knows how a light bends and how a surface blurs what it covers.
//! It sits above the rasteriser and the tokens and knows nothing above itself.

#![no_std]

pub mod backdrop;
pub mod glass;
pub mod refraction;
