//! The tokens crate, tested on the host with no kernel anywhere.

use tokens::theme::Theme;
use tokens::tokens::{color, space};

#[test]
fn the_compiled_defaults_are_neutral() {
    // The palette rule: R, G and B within a step or two of each other, so
    // nothing reads as blue, green or warm.
    let theme = Theme::DEFAULT;
    for c in [
        theme.color.ink_top,
        theme.color.ink_bottom,
        theme.color.panel_tint,
        theme.color.raised,
        theme.color.text_primary,
        theme.color.text_secondary,
        theme.color.hairline,
    ] {
        let high = c.r.max(c.g).max(c.b) as i32;
        let low = c.r.min(c.g).min(c.b) as i32;
        assert!(high - low <= 2, "colour is not neutral: {}, {}, {}", c.r, c.g, c.b);
    }
    assert_eq!(space::UNIT, 4);
    assert_eq!(color::TEXT_PRIMARY.a, 255);
}

#[test]
fn a_theme_file_overrides_and_leaves_the_rest_alone() {
    let text = "# a comment\nink_top = #101010\nunit = 8\nnot_a_key = 1\n";
    let theme = Theme::parse(text);
    assert_eq!(theme.color.ink_top.r, 0x10);
    assert_eq!(theme.metrics.unit, 8);
    // Untouched keys keep their compiled default.
    assert_eq!(theme.color.text_primary.r, Theme::DEFAULT.color.text_primary.r);
}

#[test]
fn a_malformed_value_keeps_the_default() {
    let theme = Theme::parse("ink_top = not-a-colour\nunit = twelve\n");
    assert_eq!(theme.color.ink_top.r, Theme::DEFAULT.color.ink_top.r);
    assert_eq!(theme.metrics.unit, Theme::DEFAULT.metrics.unit);
}
