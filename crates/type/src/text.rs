//! Text: the pen, the atlas, and nothing else.
//!
//! A style is a size of a face, already rasterised and kerning-baked. Drawing
//! a string walks the glyphs, adds the pair's kerning before each one, blits
//! its coverage as alpha and moves the pen by its advance. Positions are whole
//! pixels, so 1:1 text lands on the pixel grid and stays crisp.
//!
//! There is no shaping here on purpose: the atlas carries one glyph per
//! character, and the build step has already folded in the kerning. That is
//! the whole text stack a kernel with no allocator can afford.

use crate::atlas::{
    Face, MONO_11, MONO_13, SANS_12, SANS_13, SANS_14, SANS_15, SANS_16, SANS_17, SANS_18,
    SANS_20, SANS_22, SANS_24, SANS_28, SANS_32, SANS_36, SANS_48, SANS_64, WEIGHTED,
};
use gfx::Draw;
use gfx::blend::Color;
use gfx::surface::{Rect, Surface};

pub use tokens::text::Style;

/// Which atlas face draws a style. The scale is data; the face is type.
pub trait FaceOf {
    fn face(self) -> &'static Face;
    fn line_height(self) -> i32;
    fn ascent(self) -> i32;
    fn descent(self) -> i32;
    fn size_px(self) -> i32;
}

impl FaceOf for Style {

    fn face(self) -> &'static Face {
        match self {
            Style::Sans12 => &SANS_12,
            Style::Sans15 => &SANS_15,
            Style::Sans17 => &SANS_17,
            Style::Sans22 => &SANS_22,
            Style::Sans28 => &SANS_28,
            Style::Sans13 => &SANS_13,
            Style::Sans14 => &SANS_14,
            Style::Sans16 => &SANS_16,
            Style::Sans18 => &SANS_18,
            Style::Sans20 => &SANS_20,
            Style::Sans24 => &SANS_24,
            Style::Sans32 => &SANS_32,
            Style::Sans36 => &SANS_36,
            Style::Sans48 => &SANS_48,
            Style::Sans64 => &SANS_64,
            Style::Mono11 => &MONO_11,
            Style::Mono13 => &MONO_13,
        }
    }

    /// Height of one line, rounded up to whole pixels.
    fn line_height(self) -> i32 {
        (self.face().line_height + 63) >> 6
    }

    /// Baseline to the top of the line box.
    fn ascent(self) -> i32 {
        (self.face().ascent + 63) >> 6
    }

    fn descent(self) -> i32 {
        (self.face().descent + 63) >> 6
    }

    fn size_px(self) -> i32 {
        self.face().size_px as i32
    }
}


/// The nearest baked face to a size and a weight.
///
/// A page asks for both - `font-extrabold` at 66 px - and the atlas carries the
/// weights the page actually uses rather than every weight at every rung. The
/// size is chosen first, because a heading at the wrong size is a different
/// design, and the weight second, because a heading in the wrong weight is a
/// different tone. A weight that was never baked falls back to the nearest one
/// at that size, and a size with no weighted face falls back to the regular.
pub fn face_for(px: i32, weight: u16) -> &'static Face {
    let mut best_size = i32::MAX;
    for entry in WEIGHTED.iter() {
        let distance = (entry.0 - px).abs();
        if distance < best_size {
            best_size = distance;
        }
    }
    let mut best: Option<(u16, &'static Face)> = None;
    for entry in WEIGHTED.iter() {
        if (entry.0 - px).abs() != best_size {
            continue;
        }
        let distance = (entry.1 as i32 - weight as i32).unsigned_abs() as u16;
        if best.is_none() || distance < best.unwrap().0 {
            best = Some((distance, entry.2));
        }
    }
    match best {
        Some((_, face)) => face,
        None => &SANS_16,
    }
}

/// The font the filesystem gave us, installed once at startup. Above the
/// threshold the styles draw from it; below, they keep the atlas, which is
/// hinted and kerned at build time and is what the desktop's look was approved
/// at. A hybrid on purpose: real type where it is large and judged, the cut
/// face where it is small and read all day.
static mut FILE_FONT: Option<font::Font<'static>> = None;
static mut FILE_THRESHOLD: i32 = 17;

/// Installs a font read from the filesystem. Returns whether it parsed; a font
/// that does not parse leaves the atlas in place, which is the safe answer.
pub fn install(bytes: &'static [u8]) -> bool {
    match font::Font::parse(bytes) {
        Some(parsed) => {
            // SAFETY: written once, before the first frame.
            unsafe { FILE_FONT = Some(parsed) };
            true
        }
        None => false,
    }
}

/// Where the file takes over from the atlas, in pixels.
pub fn set_file_threshold(px: i32) {
    // SAFETY: as above; read on every draw.
    unsafe { FILE_THRESHOLD = px };
}

fn file_font() -> Option<&'static font::Font<'static>> {
    // SAFETY: written once at startup, read afterwards.
    unsafe { (*::core::ptr::addr_of!(FILE_FONT)).as_ref() }
}

/// Draws `text` from the font file: the pen in 1/64 of a pixel so a line does
/// not lose a pixel a glyph to rounding, each glyph's outline rasterised at this
/// size and blended as coverage, and the font's own GPOS pair kerning applied
/// between glyphs. No hinting: that is what the atlas still does, and why the
/// file only takes the sizes where hinting matters least.
fn draw_file(
    target: &Surface,
    x: i32,
    baseline: i32,
    text: &str,
    px: f32,
    color: Color,
    clip: Rect,
    loaded: &font::Font<'static>,
) {
    const BOX: usize = 96;
    const BASELINE: i32 = 72;
    let mut pen = (x as i64) << 6;
    let mut coverage = [0u8; BOX * BOX];
    let mut previous: Option<u16> = None;
    for character in text.chars() {
        let glyph = match loaded.glyph(character) {
            Some(glyph) => glyph,
            None => continue,
        };
        if let Some(left) = previous {
            let kern = loaded.kerning(left, glyph) as f32 * px / loaded.units_per_em as f32;
            pen += (kern * 64.0) as i64;
        }
        previous = Some(glyph);
        let advance = loaded.advance(glyph).unwrap_or(0) as f32 * px / loaded.units_per_em as f32;
        if character != ' ' {
            if let Some(outline) = loaded.outline(glyph) {
                let scale = px / loaded.units_per_em as f32;
                if let Some(ink) = font::rasterise(
                    &outline,
                    scale,
                    0.0,
                    BASELINE as f32,
                    BOX,
                    BOX,
                    &mut coverage,
                ) {
                    let origin = (pen >> 6) as i32;
                    let area = Rect::new(
                        origin + ink.left,
                        baseline - BASELINE + ink.top,
                        ink.right - ink.left,
                        ink.bottom - ink.top,
                    )
                    .intersect(clip)
                    .intersect(target.bounds());
                    if !area.is_empty() {
                        for y in area.y..area.bottom() {
                            let row = (y - (baseline - BASELINE)) as usize;
                            for column_x in area.x..area.right() {
                                let column = (column_x - origin) as usize;
                                if column >= BOX || row >= BOX {
                                    continue;
                                }
                                let value = coverage[row * BOX + column];
                                if value == 0 {
                                    continue;
                                }
                                target.blend(column_x, y, color.scaled_alpha(value as u32, 255));
                            }
                        }
                    }
                }
            }
        }
        pen += (advance * 64.0) as i64;
    }
}

/// How wide `text` is with this style, kerning included.
pub fn width(text: &str, style: Style) -> i32 {
    // SAFETY: the threshold is written once at startup.
    let threshold = unsafe { FILE_THRESHOLD };
    if style.size_px() >= threshold {
        if let Some(loaded) = file_font() {
            return loaded.measure_kerned_px(text, style.size_px() as f32);
        }
    }
    let face = style.face();
    let mut pen: i64 = 0;
    let mut previous: Option<char> = None;
    for character in text.chars() {
        if let Some(left) = previous {
            pen += face.kerning(left, character) as i64;
        }
        pen += face.glyph(character).advance as i64;
        previous = Some(character);
    }
    ((pen + 32) >> 6) as i32
}

/// How wide `text` is in one face, in pixels.
pub fn width_face(text: &str, face: &'static Face) -> i32 {
    let mut pen: i64 = 0;
    let mut previous: Option<char> = None;
    for character in text.chars() {
        if let Some(left) = previous {
            pen += face.kerning(left, character) as i64;
        }
        pen += face.glyph(character).advance as i64;
        previous = Some(character);
    }
    ((pen + 32) >> 6) as i32
}

/// Draws `text` in one face, baseline at `baseline`, clipped to `clip`.
/// The line in visual order, and whether each character sits in a
/// right-to-left run.
///
/// This is UAX#9 as unicode-bidi implements it, not an approximation: the
/// paragraph is split into runs at the levels the algorithm assigns, the runs
/// are laid out in visual order, and the characters inside a right-to-left run
/// are reversed. What it does NOT do is shape - an Arabic letter still has one
/// glyph per code point, joined forms come later with harfrust - so this moves
/// the boxes to the right places and does not yet join them.
pub fn visual_order(text: &str, base_ltr: bool) -> alloc::vec::Vec<(char, bool)> {
    use unicode_bidi::{BidiInfo, Level};
    let mut out = alloc::vec::Vec::with_capacity(text.len());
    let base = if base_ltr { Level::ltr() } else { Level::rtl() };
    let bidi = BidiInfo::new(text, Some(base));
    if bidi.paragraphs.is_empty() {
        for character in text.chars() {
            out.push((character, false));
        }
        return out;
    }
    let para = &bidi.paragraphs[0];
    let (_levels, runs) = bidi.visual_runs(para, para.range.clone());
    for run in runs {
        let rtl = bidi.levels[run.start].is_rtl();
        if rtl {
            /* Reversed by CHARACTER, not by byte: a run boundary is a character
             * boundary, but every byte offset between them is not, and slicing
             * at one panics - which is how the first version of this killed the
             * render half way down the page. */
            let mut starts: alloc::vec::Vec<usize> = alloc::vec::Vec::new();
            for (offset, _) in text[run.clone()].char_indices() {
                starts.push(run.start + offset);
            }
            for index in starts.into_iter().rev() {
                if let Some(character) = text[index..].chars().next() {
                    out.push((character, true));
                }
            }
        } else {
            for character in text[run.clone()].chars() {
                out.push((character, false));
            }
        }
    }
    out
}

/// The order one line's items are placed in, left to right.
///
/// `text` is the line's text parts concatenated in logical order and `ends[i]`
/// is the byte offset where item i ends, so item i covers [ends[i-1], ends[i]).
/// The runs come from UAX#9 over the whole line; an item belongs to the run its
/// first byte falls in, and inside a right-to-left run the items are reversed.
/// Nothing about an item changes - its element, font and colour travel with it -
/// which is the whole point of ordering items rather than joining their text.
pub fn item_visual_order(text: &str, ends: &[i32], base_ltr: bool) -> alloc::vec::Vec<i32> {
    use unicode_bidi::{BidiInfo, Level};
    let mut out = alloc::vec::Vec::with_capacity(ends.len());
    let base = if base_ltr { Level::ltr() } else { Level::rtl() };
    let bidi = BidiInfo::new(text, Some(base));
    if bidi.paragraphs.is_empty() {
        for index in 0..ends.len() {
            out.push(index as i32);
        }
        return out;
    }
    let para = &bidi.paragraphs[0];
    let (_levels, runs) = bidi.visual_runs(para, para.range.clone());
    for run in runs {
        let rtl = bidi.levels[run.start].is_rtl();
        let mut members: alloc::vec::Vec<i32> = alloc::vec::Vec::new();
        let mut start = 0i32;
        for (index, end) in ends.iter().enumerate() {
            let item_start = start;
            start = *end;
            if item_start >= run.start as i32 && item_start < run.end as i32 {
                members.push(index as i32);
            }
        }
        if rtl {
            members.reverse();
        }
        out.extend(members);
    }
    out
}

pub fn draw_face(
    target: &Surface,
    x: i32,
    baseline: i32,
    text: &str,
    face: &'static Face,
    color: Color,
    clip: Rect,
    base_ltr: bool,
) {
    if color.a == 0 || text.is_empty() {
        return;
    }
    let mut pen = (x as i64) << 6;
    let mut previous: Option<char> = None;
    for (character, right_to_left) in visual_order(text, base_ltr) {
        /* Kerning is a pair of neighbours in LOGICAL order; inside a reversed
         * run the neighbour relationship is different, so a right-to-left
         * character takes its advance and no kern until shaping exists. */
        if let Some(left) = previous {
            if !right_to_left {
                pen += face.kerning(left, character) as i64;
            }
        }
        let glyph = face.glyph(character);
        let glyph_x = (pen >> 6) as i32 + glyph.bearing_x as i32;
        let glyph_y = baseline - glyph.bearing_y as i32 - glyph.height as i32;
        blit(target, face, glyph, glyph_x, glyph_y, color, clip);
        pen += glyph.advance as i64;
        previous = Some(character);
    }
}

/// Draws `text` with its baseline at `baseline`, clipped to `clip`.
pub fn draw(
    target: &Surface,
    x: i32,
    baseline: i32,
    text: &str,
    style: Style,
    color: Color,
    clip: Rect,
) {
    if color.a == 0 || text.is_empty() {
        return;
    }
    // SAFETY: the threshold is written once at startup.
    let threshold = unsafe { FILE_THRESHOLD };
    if style.size_px() >= threshold {
        if let Some(loaded) = file_font() {
            draw_file(target, x, baseline, text, style.size_px() as f32, color, clip, loaded);
            return;
        }
    }
    let face = style.face();
    let mut pen = (x as i64) << 6;
    let mut previous: Option<char> = None;

    for character in text.chars() {
        if let Some(left) = previous {
            pen += face.kerning(left, character) as i64;
        }
        let glyph = face.glyph(character);
        let glyph_x = (pen >> 6) as i32 + glyph.bearing_x as i32;
        let glyph_y = baseline - glyph.bearing_y as i32 - glyph.height as i32;
        blit(target, face, glyph, glyph_x, glyph_y, color, clip);
        pen += glyph.advance as i64;
        previous = Some(character);
    }
}

/// The baseline that centres a line of `style` vertically inside `rect`.
pub fn baseline_in(rect: Rect, style: Style) -> i32 {
    rect.y + (rect.h - style.line_height()) / 2 + style.ascent()
}

/// Draws `text` with its line box starting at `top`.
pub fn draw_top(
    target: &Surface,
    x: i32,
    top: i32,
    text: &str,
    style: Style,
    color: Color,
    clip: Rect,
) {
    draw(target, x, top + style.ascent(), text, style, color, clip);
}

/// Draws `text` so that it ends at `right`.
pub fn draw_right(
    target: &Surface,
    right: i32,
    baseline: i32,
    text: &str,
    style: Style,
    color: Color,
    clip: Rect,
) {
    draw(target, right - width(text, style), baseline, text, style, color, clip);
}

/// Draws `text` centred on `center_x`.
pub fn draw_centered(
    target: &Surface,
    center_x: i32,
    baseline: i32,
    text: &str,
    style: Style,
    color: Color,
    clip: Rect,
) {
    draw(
        target,
        center_x - width(text, style) / 2,
        baseline,
        text,
        style,
        color,
        clip,
    );
}

fn blit(
    target: &Surface,
    face: &Face,
    glyph: &crate::atlas::Glyph,
    glyph_x: i32,
    glyph_y: i32,
    color: Color,
    clip: Rect,
) {
    let width = glyph.width as i32;
    let height = glyph.height as i32;
    if width == 0 || height == 0 {
        return;
    }
    let area = Rect::new(glyph_x, glyph_y, width, height)
        .intersect(clip)
        .intersect(target.bounds());
    if area.is_empty() {
        return;
    }

    for y in area.y..area.bottom() {
        let row = (y - glyph_y) as usize;
        for x in area.x..area.right() {
            let coverage = face.coverage(glyph, (x - glyph_x) as usize, row);
            if coverage == 0 {
                continue;
            }
            target.blend(x, y, color.scaled_alpha(coverage as u32, 255));
        }
    }
}
