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

/// What the face itself makes of the sequences this system draws by rule.
///
/// The joining analysis bakes lam-alef because the script requires that
/// ligature. Whether the face has any OTHER required ligature is a question
/// about the font, not about the renderer, so it is asked here with the same
/// shaper the build uses: shape the sequence, count the glyphs.
#[test]
fn what_the_face_itself_ligates() {
    let bytes = std::fs::read("../../assets/fonts/IBMPlexSansArabic-Regular.ttf").expect("the font");
    let face = rustybuzz::Face::from_slice(&bytes, 0).expect("a face");
    for (name, text) in [
        ("lam-alef", "\u{0644}\u{0627}"),
        ("allah", "\u{0627}\u{0644}\u{0644}\u{0647}"),
        ("beh-beh joined", "\u{0628}\u{0628}"),
    ] {
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(text);
        let shaped = rustybuzz::shape(&face, &[], buffer);
        let glyphs: Vec<u32> = shaped.glyph_infos().iter().map(|info| info.glyph_id).collect();
        println!("{name}: {} characters -> {} glyphs {:?}", text.chars().count(), glyphs.len(), glyphs);
    }
}
