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
    /// Browser ladder: a stylesheet asks for this size and the nearest rung draws it.
    Sans13,
    /// Browser ladder: a stylesheet asks for this size and the nearest rung draws it.
    Sans14,
    /// Browser ladder: a stylesheet asks for this size and the nearest rung draws it.
    Sans16,
    /// Browser ladder: a stylesheet asks for this size and the nearest rung draws it.
    Sans18,
    /// Browser ladder: a stylesheet asks for this size and the nearest rung draws it.
    Sans20,
    /// Browser ladder: a stylesheet asks for this size and the nearest rung draws it.
    Sans24,
    /// Browser ladder: a stylesheet asks for this size and the nearest rung draws it.
    Sans32,
    /// Browser ladder: a stylesheet asks for this size and the nearest rung draws it.
    Sans36,
    /// Browser ladder: a stylesheet asks for this size and the nearest rung draws it.
    Sans48,
    /// Browser ladder: a stylesheet asks for this size and the nearest rung draws it.
    Sans64,
    /// Numbers in a column, keyboard hints.
    Mono11,
    /// Measured values, which must not jitter as they change.
    Mono13,
}
