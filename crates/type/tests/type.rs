//! Type, tested on the host: the baked atlas measures real text.

use ty::atlas::{MONO_13, SANS_15, SANS_22};
use ty::text::{width, Style};

#[test]
fn every_style_has_a_face_with_an_atlas() {
    for style in [
        Style::Sans12,
        Style::Sans15,
        Style::Sans17,
        Style::Sans22,
        Style::Mono11,
        Style::Mono13,
    ] {
        let face = ty::text::FaceOf::face(style);
        assert!(face.size_px > 0, "no size for {style:?}");
        assert!(!face.glyphs.is_empty(), "no glyphs for {style:?}");
    }
}

#[test]
fn an_advance_is_the_sum_of_the_glyphs() {
    let one = width("i", Style::Sans15);
    let many = width("iii", Style::Sans15);
    assert!(one > 0, "an advance of zero");
    assert!(many > one, "advance does not grow with the text");
}

#[test]
fn the_mono_face_has_equal_advances_and_the_sans_face_does_not() {
    let narrow = width("i", Style::Mono13);
    let wide = width("m", Style::Mono13);
    assert_eq!(narrow, wide, "mono face is not monospaced");
    assert_ne!(width("i", Style::Sans22), width("m", Style::Sans22));
    // The three faces are three sizes, not one.
    assert!(SANS_22.size_px > SANS_15.size_px);
    assert!(SANS_15.size_px > MONO_13.size_px);
}
