//! The glyph atlas, baked at build time.
//!
//! `build.rs` rasterises IBM Plex into one 8-bit coverage page per style and
//! writes the glyph table beside it; this module is the thin reader: where a
//! glyph's pixels are, where its ink sits relative to the pen, how far the pen
//! moves, and how much the pair in front of it tightens.
//!
//! All metrics are 26.6 fixed point: one pixel is 64.

/// One glyph, as it sits in the page and relative to the pen.
#[derive(Clone, Copy)]
pub struct Glyph {
    pub width: u8,
    pub height: u8,
    /// Left edge of the ink, from the pen position.
    pub bearing_x: i8,
    /// Bottom edge of the ink, from the baseline, upwards.
    pub bearing_y: i8,
    /// How far the pen advances, in 26.6.
    pub advance: i16,
    pub atlas_x: u16,
    pub atlas_y: u16,
}

/// One rasterised style: the page, its metrics, and its kerning matrix.
pub struct Face {
    pub name: &'static str,
    pub size_px: u32,
    pub atlas_width: usize,
    pub atlas_height: usize,
    /// One byte of coverage per pixel, row-major.
    pub data: &'static [u8],
    /// Baseline to the top of the line box, 26.6, positive downwards.
    pub ascent: i32,
    /// Baseline to the bottom of the line box, 26.6, positive downwards.
    pub descent: i32,
    pub line_height: i32,
    pub glyphs: &'static [Glyph],
    /// `kerning[left * ASCII_COUNT + right]`, in eighths of a pixel.
    pub kerning: &'static [i8],
}

include!(concat!(env!("OUT_DIR"), "/fonts.rs"));

pub const ASCII_FIRST: u32 = 0x20;
pub const ASCII_LAST: u32 = 0x7e;
pub const ASCII_COUNT: usize = 95;

/// Characters outside ASCII that the atlas carries, in table order after it.
const EXTRA: [char; 10] = [
    '\u{00b7}', '\u{2022}', '\u{2026}', '\u{2014}', '\u{00d7}', '\u{2190}', '\u{2191}', '\u{2192}',
    '\u{2193}', '\u{00b0}',
];

/// Which table slot a character occupies, or the fallback for one the atlas
/// does not carry. Missing glyphs become `?` rather than nothing, so a
/// mistake shows up on screen instead of vanishing.
pub fn slot(character: char) -> usize {
    let code = character as u32;
    if (ASCII_FIRST..=ASCII_LAST).contains(&code) {
        return (code - ASCII_FIRST) as usize;
    }
    for (index, extra) in EXTRA.iter().enumerate() {
        if *extra == character {
            return ASCII_COUNT + index;
        }
    }
    (b'?' as u32 - ASCII_FIRST) as usize
}

impl Face {
    pub fn glyph(&self, character: char) -> &Glyph {
        &self.glyphs[slot(character)]
    }

    /// Kerning between two characters, in 26.6 pixels. Only ASCII pairs carry
    /// kerning: that is what the font's pair table was baked for.
    pub fn kerning(&self, left: char, right: char) -> i32 {
        let a = left as u32;
        let b = right as u32;
        if !(ASCII_FIRST..=ASCII_LAST).contains(&a) || !(ASCII_FIRST..=ASCII_LAST).contains(&b) {
            return 0;
        }
        let index = (a - ASCII_FIRST) as usize * ASCII_COUNT + (b - ASCII_FIRST) as usize;
        (self.kerning[index] as i32) * 8
    }

    /// One pixel of a glyph's coverage.
    #[inline]
    pub fn coverage(&self, glyph: &Glyph, x: usize, y: usize) -> u8 {
        let index = (glyph.atlas_y as usize + y) * self.atlas_width + glyph.atlas_x as usize + x;
        self.data[index]
    }
}
