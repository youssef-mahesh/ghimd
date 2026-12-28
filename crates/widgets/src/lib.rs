//! The widgets: the nine components and the icon set, drawn only from tokens
//! and shapes.
//!
//! Every component here is a struct with a `paint`, a state and a rect. None
//! of them knows what a desktop is, where it is placed, or what it is for: a
//! Button draws a button wherever it is put. That is what lets the same code
//! serve the rail, the panels and the command bar.

#![no_std]

pub mod component;
pub mod icons;
