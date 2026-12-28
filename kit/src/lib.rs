//! Lubb's kit: the render stack, the design tokens, the components and the
//! services a program on this system is built from.
//!
//! The kit is `no_std` and allocates nothing: every buffer is either a
//! caller's or a static. It is the bottom of the dependency order — the
//! desktop depends on it, the kernel depends on the desktop, and nothing in
//! here knows that either of them exists.

#![no_std]

// The rasteriser is its own crate. These keep the paths inside the kit short:
// `crate::surface::Rect` and `crate::shape::Shape` mean what they always did.
pub use ::gfx::{blend, fmt, shape, surface};
pub use ::gfx::Draw;

// What a surface asks for and what it is given: §5 of the visual guide.
pub mod material;

// The glass and the motion are crates too; these keep the short paths.
pub mod backdrop {
    pub use ::glass::backdrop::*;
}
pub mod glass {
    pub use ::glass::glass::*;
}
pub mod refraction {
    pub use ::glass::refraction::*;
}
pub mod motion {
    pub use ::motion::*;
}

// Type is a crate: the atlas and the layout that draws with it.
pub mod atlas {
    pub use ::ty::atlas::*;
}
pub mod text {
    pub use ::ty::text::*;
}

// The widgets are a crate: components and icons, drawn from tokens and shapes.
pub mod component {
    pub use ::widgets::component::*;
}
pub mod icons {
    pub use ::widgets::icons::*;
}
// The services are the ABI's contract, with mocks for the host.
pub mod service {
    pub use ::abi::service::*;
}
// The tokens crate owns the values and the theme structure. These two names
// keep the paths inside the kit short: `crate::tokens::space::MD` and
// `crate::theme::Theme` still mean what they always meant.
pub mod theme {
    pub use ::tokens::theme::*;
}
pub mod tokens {
    pub use ::tokens::tokens::*;
}
