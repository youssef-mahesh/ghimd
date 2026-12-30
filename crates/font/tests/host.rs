//! The font crate against the host's own font library.
//!
//! fontTools is a separate implementation of the same specification, written by
//! other people from the same document. If our parser and it disagree on a
//! table, one of us is wrong and the numbers say which.

use lubb_font::{rasterise, Font};

fn font() -> Vec<u8> {
    std::fs::read("../../assets/fonts/IBMPlexSans-Regular.ttf").expect("the font")
}

#[test]
fn metrics_match_fonttools() {
    let data = font();
    let font = Font::parse(&data).expect("a TrueType font");
    // From fontTools on the same file.
    assert_eq!(font.units_per_em, 1000);
    assert_eq!(font.ascender, 1025);
    assert_eq!(font.descender, -275);
    assert_eq!(font.line_gap, 0);
    assert_eq!(font.num_glyphs, 1076);
    assert!(font.glyph('L').is_some());
}

#[test]
fn advances_match_fonttools() {
    let data = font();
    let font = Font::parse(&data).expect("a TrueType font");
    // fontTools: L 501, u 568, b 580, space 236, 0 600, 8 600, A 641.
    for (character, units) in [('L', 501u16), ('u', 568), ('b', 580), (' ', 236), ('0', 600), ('8', 600), ('A', 641)] {
        let glyph = font.glyph(character).expect("a glyph");
        assert_eq!(font.advance(glyph), Some(units), "advance of {:?}", character);
    }
    // "Lubb 08" is 3665 units, which at 16 px is 58.64.
    let width = font.measure_px("Lubb 08", 16.0);
    assert_eq!(width, 59, "58.64 rounds to 59");
}

#[test]
fn outline_of_a_matches_fonttools() {
    let data = font();
    let font = Font::parse(&data).expect("a TrueType font");
    let glyph = font.glyph('A').expect("a glyph");
    let outline = font.outline(glyph).expect("an outline");
    // fontTools: two contours, twelve points, bbox 23 0 618 698.
    assert_eq!(outline.contours, 2);
    assert_eq!(outline.count, 12);
    assert_eq!(outline.bbox, (23, 0, 618, 698));
}

#[test]
fn rasterised_a_is_an_a() {
    let data = font();
    let font = Font::parse(&data).expect("a TrueType font");
    let glyph = font.glyph('A').expect("a glyph");
    let outline = font.outline(glyph).expect("an outline");
    let (width, height) = (96usize, 96usize);
    let mut coverage = vec![0u8; width * height];
    let scale = 64.0 / font.units_per_em as f32;
    let ink = rasterise(&outline, scale, 8.0, 80.0, width, height, &mut coverage)
        .expect("ink on the page");
    println!(
        "ink {} {} {} {} area {:.2}",
        ink.left, ink.top, ink.right, ink.bottom, ink.area
    );
    // The 'A' is 595 units wide and 698 tall, which at 64 px is 38.08 by 44.67
    // pixels. A coverage raster touches every pixel the outline enters, so the
    // box is the two partial pixels wider than the ideal: 9 to 48 across and
    // 35 to 80 down, from a pen at x 8 and a baseline at y 80.
    assert_eq!((ink.left, ink.top, ink.right, ink.bottom), (9, 35, 48, 80));
    // A capital A is mostly ink: its area is about half its box, and a raster
    // that filled the box or filled nothing would both be wrong.
    let box_area = ((ink.right - ink.left) * (ink.bottom - ink.top)) as f32;
    let ratio = ink.area / box_area;
    println!("area ratio {:.3}", ratio);
    // The host's own render of the same glyph at the same size, through
    // FreeType: bbox 9 35 48 80, area 544.53, ratio 0.310. Ours is 529.15 and
    // 0.302 - the same box to the pixel, and 2.8% less ink because FreeType
    // hints and this does not. A different glyph, a wrong scale or a flipped
    // axis would not land inside these bounds.
    assert!(ratio > 0.28 && ratio < 0.34, "ratio {:.3}", ratio);
    assert!((ink.area - 544.53).abs() < 0.05 * 544.53, "area {:.2}", ink.area);
}
