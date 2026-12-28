//! The type scale, as data: which style a piece of text is, not which face
//! draws it. The faces belong to the type crate.

/// The sizes the kit is allowed to use. Anything else does not exist.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// Micro labels, the smallest text on screen.
    Sans12,
    /// Body text.
    Sans15,
    /// Section titles and row titles.
    Sans17,
    /// Headings and the greeting.
    Sans22,
    /// A window's title: the one step above a heading, so a title outranks the
    /// caption under it in the type itself.
    Sans28,
    /// Numbers in a column, keyboard hints.
    Mono11,
    /// Measured values, which must not jitter as they change.
    Mono13,
}
