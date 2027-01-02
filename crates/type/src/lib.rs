//! Type: the atlas baked at build time and the layout that draws with it.
//!
//! A kernel with no allocator cannot carry a TrueType rasteriser, so the faces
//! are rasterised on the build machine and embedded as an antialiased coverage
//! atlas with real advances and real kerning. This crate measures and draws
//! with it; the numbers it draws at come from the tokens.

#![no_std]

extern crate alloc;

pub mod arabic;
pub mod atlas;
pub mod joining_table;
pub mod text;

pub use text::{FaceOf, Style};
