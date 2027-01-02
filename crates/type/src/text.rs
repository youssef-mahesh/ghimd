//! Text: the pen, the atlas, and the Arabic face, and nothing else.
//!
//! A style is a size of a face, already rasterised and kerning-baked. Drawing
//! a string walks the glyphs, adds the pair's kerning before each one, blits
//! its coverage as alpha and moves the pen by its advance. Positions are whole
//! pixels, so 1:1 text lands on the pixel grid and stays crisp.
//!
//! Latin has one glyph per character and the atlas carries it: the build step
//! folded in the hinting and the kerning, which is what a kernel with no
//! allocator can afford for text it draws all day at small sizes.
//!
//! Arabic cannot work that way. A letter's shape depends on its neighbours, so
//! there is no "the glyph for this character" to bake - there are four, and
//! which one is drawn is a decision taken over the word. That decision is
//! `crate::arabic`: it walks the logical string, names a form for each letter,
//! and hands back a glyph number. The glyph itself comes from the Arabic face
//! as an outline, rasterised here at the size asked for, because the same
//! outline answers every size while four baked forms at every size would cost
//! megabytes. Above the file threshold the Latin does the same thing, for the
//! same reason.

use crate::atlas::{
    Face, MONO_11, MONO_13, SANS_12, SANS_13, SANS_14, SANS_15, SANS_16, SANS_17, SANS_18,
    SANS_20, SANS_22, SANS_24, SANS_28, SANS_32, SANS_36, SANS_48, SANS_64, WEIGHTED,
};
use crate::arabic;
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

/// The Arabic face, installed once at startup, and the glyph numbers that go
/// with it.
///
/// The numbers in `arabic::GLYPHS` were baked from one file: a copy that
/// differed by a byte would draw different letters under the same numbers. So
/// the bytes are fingerprinted before they are trusted, and a mismatch is
/// refused loudly rather than drawn.
static mut ARABIC_FONT: Option<font::Font<'static>> = None;

pub fn install_arabic(bytes: &'static [u8]) -> bool {
    if bytes.len() != arabic::FONT_BYTES || fnv(bytes) != arabic::FONT_FNV {
        return false;
    }
    match font::Font::parse(bytes) {
        Some(parsed) => {
            // SAFETY: written once, before the first frame.
            unsafe { ARABIC_FONT = Some(parsed) };
            true
        }
        None => false,
    }
}

pub fn arabic_installed() -> bool {
    // SAFETY: written once at startup, read afterwards.
    unsafe { (*::core::ptr::addr_of!(ARABIC_FONT)).is_some() }
}

fn arabic_font() -> Option<&'static font::Font<'static>> {
    // SAFETY: as above.
    unsafe { (*::core::ptr::addr_of!(ARABIC_FONT)).as_ref() }
}

/// FNV-1a 64, the hash the build prints, so two fingerprints can be compared by
/// eye.
fn fnv(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash = (hash ^ *byte as u64).wrapping_mul(0x100000001b3);
    }
    hash
}

/// The shaped run for a string, or `None` when there is nothing to shape: no
/// Arabic in it, or no Arabic face installed.
fn shaped_for(text: &str) -> Option<alloc::vec::Vec<arabic::Shaped>> {
    if arabic_font().is_none() || !text.chars().any(arabic::is_arabic) {
        return None;
    }
    Some(arabic::shape(text))
}

/// Draws `text` from the font file: the pen in 1/64 of a pixel so a line does
/// not lose a pixel a glyph to rounding, each glyph's outline rasterised at this
/// size and blended as coverage, and the font's own GPOS pair kerning applied
/// between glyphs. No hinting: that is what the atlas still does, and why the
/// file only takes the sizes where hinting matters least.
/// Instrument: how many characters, glyphs, rasterised outlines and blitted
/// boxes the last draws went through. Read by the browser's probe; the numbers
/// say where a run of text stops existing when nothing appears on the screen.
pub static DRAW_CHARS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub static DRAW_GLYPHS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub static DRAW_RASTERISED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub static DRAW_BLITTED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// The same four for the baked-atlas path, which is what sizes below the
/// threshold use and what a missing font file falls back to.
pub static ATLAS_CHARS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub static ATLAS_GLYPHS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub static ATLAS_BLITS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// Glyph boxes that fell outside the clip or the screen, and the pixels actually
/// blended. Together they say whether a run was drawn and lost, or never drawn.
pub static ATLAS_OFFSCREEN: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub static ATLAS_PIXELS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// The last glyph box a blit was asked for: baseline, bearing_y, height and the
/// resulting top. Four numbers that say why a box lands where it does.
pub static LAST_BASELINE: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub static LAST_BEARING_Y: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub static LAST_HEIGHT: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub static LAST_GLYPH_TOP: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// Whether a font file was installed at startup. A run of large text that draws
/// nothing is a different fault depending on this answer.
pub fn file_font_installed() -> bool {
    file_font().is_some()
}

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
    let mut pen = (x as i64) << 6;
    let mut coverage = [0u8; OUTLINE_BOX * OUTLINE_BOX];
    let mut previous: Option<u16> = None;
    for character in text.chars() {
        DRAW_CHARS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let glyph = match loaded.glyph(character) {
            Some(glyph) => glyph,
            None => continue,
        };
        DRAW_GLYPHS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        if let Some(left) = previous {
            let kern = loaded.kerning(left, glyph) as f32 * px / loaded.units_per_em as f32;
            pen += (kern * 64.0) as i64;
        }
        previous = Some(glyph);
        let advance = loaded.advance(glyph).unwrap_or(0) as f32 * px / loaded.units_per_em as f32;
        if character != ' ' {
            DRAW_RASTERISED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            draw_outline(
                target,
                baseline,
                (pen >> 6) as i32,
                px,
                glyph,
                color,
                clip,
                loaded,
                &mut coverage,
            );
        }
        pen += (advance * 64.0) as i64;
    }
}

/// The box an outline is rasterised into: a whole pixel box wide enough for the
/// largest size the atlas carries, with the baseline 72 px down so ascenders
/// and descenders both land inside it.
const OUTLINE_BOX: usize = 96;
const OUTLINE_BASELINE: i32 = 72;

/// Draws one glyph from the font file, its origin at `origin` and its baseline
/// at `baseline`. Nothing is drawn for a glyph the font has no outline for, or
/// one that does not fit the box.
fn draw_outline(
    target: &Surface,
    baseline: i32,
    origin: i32,
    px: f32,
    glyph: u16,
    color: Color,
    clip: Rect,
    loaded: &font::Font<'static>,
    coverage: &mut [u8],
) {
    let Some(outline) = loaded.outline(glyph) else {
        return;
    };
    let scale = px / loaded.units_per_em as f32;
    let Some(ink) = font::rasterise(
        &outline,
        scale,
        0.0,
        OUTLINE_BASELINE as f32,
        OUTLINE_BOX,
        OUTLINE_BOX,
        coverage,
    ) else {
        return;
    };
    let top = baseline - OUTLINE_BASELINE;
    let area = Rect::new(
        origin + ink.left,
        top + ink.top,
        ink.right - ink.left,
        ink.bottom - ink.top,
    )
    .intersect(clip)
    .intersect(target.bounds());
    if area.is_empty() {
        return;
    }
    DRAW_BLITTED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    for y in area.y..area.bottom() {
        let row = y - top;
        if row < 0 || row as usize >= OUTLINE_BOX {
            continue;
        }
        for column_x in area.x..area.right() {
            let column = column_x - origin;
            if column < 0 || column as usize >= OUTLINE_BOX {
                continue;
            }
            let value = coverage[row as usize * OUTLINE_BOX + column as usize];
            if value == 0 {
                continue;
            }
            target.blend(column_x, y, color.scaled_alpha(value as u32, 255));
        }
    }
}

/// For each character, the index of the letter a mark on it attaches to: the
/// nearest character before it that is not itself a mark. `usize::MAX` where
/// there is none.
fn base_indices(text: &str) -> alloc::vec::Vec<usize> {
    let mut out = alloc::vec::Vec::with_capacity(text.len());
    let mut last = usize::MAX;
    for (index, character) in text.chars().enumerate() {
        out.push(last);
        if arabic::joining(character) != arabic::Joining::Transparent {
            last = index;
        }
    }
    out
}

/// Rounds to the nearest whole pixel, halves away from zero: the same rule the
/// pen uses, so an anchor and a glyph origin agree.
fn round_px(value: f32) -> i32 {
    (value + if value >= 0.0 { 0.5 } else { -0.5 }) as i32
}

/// How far the pen moves after one glyph from the font file, in 26.6.
fn outline_advance(loaded: &font::Font<'static>, glyph: u16, px: f32) -> i64 {
    let units = loaded.advance(glyph).unwrap_or(0) as f32;
    ((units * px / loaded.units_per_em as f32) * 64.0 + 0.5) as i64
}

/// How wide `text` is with this style, kerning included.
pub fn width(text: &str, style: Style) -> i32 {
    /* A string with Arabic in it is measured in one face, the way it is drawn:
     * the outline at this face's size for the Arabic and the atlas for the
     * rest. Measuring it any other way would break lines in the wrong place. */
    if shaped_for(text).is_some() {
        return width_face(text, style.face());
    }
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
/// The vertical metrics of the face that will draw this size, in whole pixels:
/// ascent above the baseline, descent below it.
///
/// The same threshold that picks the face for drawing picks the metrics here,
/// because a layout that positions a line with one face's ascent and draws it
/// with another's puts the glyphs where they do not belong. Above the threshold
/// the file font answers in font units scaled to this size; below it, the baked
/// face answers in 1/64 of a pixel.
pub fn metrics_px(px: i32, weight: u16) -> (i32, i32) {
    let threshold = unsafe { FILE_THRESHOLD };
    if px >= threshold {
        if let Some(loaded) = file_font() {
            if loaded.units_per_em != 0 {
                let scale = px as f32 / loaded.units_per_em as f32;
                let ascent = (loaded.ascender as f32 * scale + 0.5) as i32;
                let descent = (-(loaded.descender as f32) * scale + 0.5) as i32;
                if ascent > 0 && descent >= 0 {
                    return (ascent, descent);
                }
            }
        }
    }
    let face = face_for(px, weight);
    ((face.ascent + 63) >> 6, (face.descent + 63) >> 6)
}

pub fn width_face(text: &str, face: &'static Face) -> i32 {
    let shaped = shaped_for(text);
    let loaded = arabic_font();
    let px = face.size_px as f32;
    let mut pen: i64 = 0;
    let mut previous: Option<char> = None;
    for (index, character) in text.chars().enumerate() {
        if let (Some(shaped), Some(loaded)) = (shaped.as_ref(), loaded) {
            if let Some(step) = shaped.get(index) {
                if step.absorbed {
                    continue;
                }
                if step.glyph != u16::MAX {
                    pen += outline_advance(loaded, step.glyph, px);
                    previous = None;
                    continue;
                }
            }
        }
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
pub fn visual_indices(text: &str, base_ltr: bool) -> alloc::vec::Vec<(usize, bool)> {
    use unicode_bidi::{BidiInfo, Level};
    let mut out = alloc::vec::Vec::with_capacity(text.len());
    let base = if base_ltr { Level::ltr() } else { Level::rtl() };
    let bidi = BidiInfo::new(text, Some(base));
    if bidi.paragraphs.is_empty() {
        for index in 0..text.chars().count() {
            out.push((index, false));
        }
        return out;
    }
    let para = &bidi.paragraphs[0];
    let (_levels, runs) = bidi.visual_runs(para, para.range.clone());
    for run in runs {
        let rtl = bidi.levels[run.start].is_rtl();
        /* Indices, not slices: the caller needs to look each character up in
         * the shaped run, and a byte offset is not a character index. A run
         * boundary is a character boundary, but every offset between them is
         * not, and slicing at one panics - which is how the first version of
         * this killed the render half way down the page. */
        let mut indices: alloc::vec::Vec<usize> = alloc::vec::Vec::new();
        let mut index = 0usize;
        for (offset, _) in text.char_indices() {
            if offset >= run.start && offset < run.end {
                indices.push(index);
            }
            index += 1;
        }
        if rtl {
            indices.reverse();
        }
        for index in indices {
            out.push((index, rtl));
        }
    }
    out
}

/// The line in visual order: each character and whether it sits in a
/// right-to-left run. Built on `visual_indices`, which is what the shaper
/// needs.
pub fn visual_order(text: &str, base_ltr: bool) -> alloc::vec::Vec<(char, bool)> {
    let characters: alloc::vec::Vec<char> = text.chars().collect();
    visual_indices(text, base_ltr)
        .into_iter()
        .filter_map(|(index, right_to_left)| {
            characters
                .get(index)
                .map(|character| (*character, right_to_left))
        })
        .collect()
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

/// A mark waiting for the letter it attaches to.
///
/// A mark cannot be drawn where it is reached: in a right-to-left run the
/// visual order of "beh fatha" is fatha then beh, so its letter has not been
/// drawn yet. It waits here, and when its letter is drawn it lands on the
/// letter's anchor - or, when it is the second of a stack, on the anchor of the
/// mark below it.
#[derive(Clone, Copy)]
struct Waiting {
    glyph: u16,
    /// Where the mark is in the string, so a stack is placed in written order.
    index: usize,
    /// The letter it attaches to: the nearest preceding character that is not
    /// itself a mark.
    base: usize,
    /// The mark immediately before it, when there is one.
    after: usize,
}

const NO_INDEX: usize = usize::MAX;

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
    let characters: alloc::vec::Vec<char> = text.chars().collect();
    let shaped = shaped_for(text);
    let loaded = arabic_font();
    let px = face.size_px as f32;
    let mut coverage = [0u8; OUTLINE_BOX * OUTLINE_BOX];
    let mut pen = (x as i64) << 6;
    let mut previous: Option<char> = None;
    /* A mark attaches to the letter it follows in LOGICAL order, and in a
     * right-to-left run that letter is drawn AFTER it: the visual order of
     * "beh fatha" is fatha then beh. So a mark cannot be drawn where it is
     * reached - its base's origin is not known yet - and it waits here for the
     * base to be drawn. Four is enough for the stacks Arabic actually uses
     * (a shadda and a vowel); past that a mark is drawn at the pen and the
     * serial line says so. */
    let mut waiting: [Waiting; 4] = [Waiting {
        glyph: 0,
        index: 0,
        base: NO_INDEX,
        after: NO_INDEX,
    }; 4];
    let mut waiting_count = 0usize;
    let bases = base_indices(text);
    for (index, right_to_left) in visual_indices(text, base_ltr) {
        let character = match characters.get(index) {
            Some(character) => *character,
            None => continue,
        };
        /* Arabic comes from the font file, at this face's size: one glyph per
         * shaped character, chosen by the joining analysis. The atlas carries
         * no Arabic, so there is nothing to fall back to but a mark a code
         * point wide, which is what this replaced. */
        if let (Some(shaped), Some(loaded)) = (shaped.as_ref(), loaded) {
            if let Some(step) = shaped.get(index) {
                if step.absorbed {
                    continue;
                }
                if step.glyph != u16::MAX {
                    let origin = (pen >> 6) as i32;
                    if arabic::joining(character) == arabic::Joining::Transparent {
                        if waiting_count < waiting.len() {
                            let after = if index > 0
                                && arabic::joining(characters[index - 1])
                                    == arabic::Joining::Transparent
                            {
                                index - 1
                            } else {
                                NO_INDEX
                            };
                            waiting[waiting_count] = Waiting {
                                glyph: step.glyph,
                                index,
                                base: bases[index],
                                after,
                            };
                            waiting_count += 1;
                            pen += outline_advance(loaded, step.glyph, px);
                            continue;
                        }
                        /* No room to wait: draw it where the pen is and say so
                         * rather than dropping it silently. */
                        draw_outline(
                            target,
                            baseline,
                            origin,
                            px,
                            step.glyph,
                            color,
                            clip,
                            loaded,
                            &mut coverage,
                        );
                        pen += outline_advance(loaded, step.glyph, px);
                        continue;
                    }
                    draw_outline(
                        target,
                        baseline,
                        origin,
                        px,
                        step.glyph,
                        color,
                        clip,
                        loaded,
                        &mut coverage,
                    );
                    pen += outline_advance(loaded, step.glyph, px);
                    previous = None;
                    /* The marks waiting for this letter, in the order they
                     * were written: the first lands on the letter's anchor,
                     * the next on the anchor of the mark below it. */
                    let mut group: [usize; 4] = [0; 4];
                    let mut group_count = 0usize;
                    for slot in 0..waiting_count {
                        if waiting[slot].base != index {
                            continue;
                        }
                        let mut at = group_count;
                        while at > 0 && waiting[group[at - 1]].index > waiting[slot].index {
                            group[at] = group[at - 1];
                            at -= 1;
                        }
                        group[at] = slot;
                        group_count += 1;
                    }
                    let scale = px / loaded.units_per_em as f32;
                    let mut placed: [usize; 4] = [0; 4];
                    let mut placed_x: [i32; 4] = [0; 4];
                    let mut placed_y: [i32; 4] = [0; 4];
                    let mut placed_count = 0usize;
                    for member in 0..group_count {
                        let slot = group[member];
                        let mark = waiting[slot];
                        let mut below: Option<(u16, i32, i32)> = None;
                        for at in 0..placed_count {
                            if waiting[placed[at]].index == mark.after {
                                below = Some((waiting[placed[at]].glyph, placed_x[at], placed_y[at]));
                                break;
                            }
                        }
                        let (offset, base_x, base_y) = match below {
                            Some((under, x, y)) => match loaded.mark_mark_offset(under, mark.glyph) {
                                Some(offset) => (Some(offset), x, y),
                                None => (loaded.mark_offset(step.glyph, mark.glyph), origin, baseline),
                            },
                            None => (loaded.mark_offset(step.glyph, mark.glyph), origin, baseline),
                        };
                        let (x, y) = match offset {
                            Some((dx, dy)) => (
                                base_x + round_px(dx as f32 * scale),
                                base_y - round_px(dy as f32 * scale),
                            ),
                            None => (origin, baseline),
                        };
                        draw_outline(
                            target,
                            y,
                            x,
                            px,
                            mark.glyph,
                            color,
                            clip,
                            loaded,
                            &mut coverage,
                        );
                        placed[placed_count] = slot;
                        placed_x[placed_count] = x;
                        placed_y[placed_count] = y;
                        placed_count += 1;
                    }
                    let mut remaining = 0usize;
                    for slot in 0..waiting_count {
                        let mut was_placed = false;
                        for at in 0..placed_count {
                            if placed[at] == slot {
                                was_placed = true;
                            }
                        }
                        if !was_placed {
                            waiting[remaining] = waiting[slot];
                            remaining += 1;
                        }
                    }
                    waiting_count = remaining;
                    continue;
                }
            }
        }
        /* Kerning is a pair of neighbours in LOGICAL order; inside a reversed
         * run the neighbour relationship is different, so a right-to-left
         * character takes its advance and no kern. */
        if let Some(left) = previous {
            if !right_to_left {
                pen += face.kerning(left, character) as i64;
            }
        }
        ATLAS_CHARS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let glyph = face.glyph(character);
        ATLAS_GLYPHS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let glyph_x = (pen >> 6) as i32 + glyph.bearing_x as i32;
        let glyph_y = baseline - glyph.bearing_y as i32 - glyph.height as i32;
        if glyph.width > 0 && glyph.height > 0 {
            ATLAS_BLITS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            LAST_BASELINE.store(baseline as usize, core::sync::atomic::Ordering::Relaxed);
            LAST_BEARING_Y.store(glyph.bearing_y as i32 as usize, core::sync::atomic::Ordering::Relaxed);
            LAST_HEIGHT.store(glyph.height as usize, core::sync::atomic::Ordering::Relaxed);
            LAST_GLYPH_TOP.store(glyph_y as i32 as usize, core::sync::atomic::Ordering::Relaxed);
        }
        blit(target, face, glyph, glyph_x, glyph_y, color, clip);
        pen += glyph.advance as i64;
        previous = Some(character);
    }
    /* A mark whose letter was never drawn: the string starts with a mark, or
     * the base was a character the font has no glyph for. Drawn at the pen,
     * which is where an unattached mark belongs. */
    if let Some(loaded) = loaded {
        for slot in 0..waiting_count {
            let mark_glyph = waiting[slot].glyph;
            draw_outline(
                target,
                baseline,
                (pen >> 6) as i32,
                px,
                mark_glyph,
                color,
                clip,
                loaded,
                &mut coverage,
            );
        }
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
        ATLAS_CHARS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        if let Some(left) = previous {
            pen += face.kerning(left, character) as i64;
        }
        let glyph = face.glyph(character);
        ATLAS_GLYPHS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let glyph_x = (pen >> 6) as i32 + glyph.bearing_x as i32;
        let glyph_y = baseline - glyph.bearing_y as i32 - glyph.height as i32;
        if glyph.width > 0 && glyph.height > 0 {
            ATLAS_BLITS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        }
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
        ATLAS_OFFSCREEN.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        return;
    }

    for y in area.y..area.bottom() {
        let row = (y - glyph_y) as usize;
        for x in area.x..area.right() {
            let coverage = face.coverage(glyph, (x - glyph_x) as usize, row);
            if coverage == 0 {
                continue;
            }
            ATLAS_PIXELS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            target.blend(x, y, color.scaled_alpha(coverage as u32, 255));
        }
    }
}
