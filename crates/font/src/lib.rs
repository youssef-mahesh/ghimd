//! A font read from a file: the tables text layout needs, and one rasteriser.
//!
//! The desktop has carried its type compiled in - a glyph set cut at build time
//! - which is right for a system that has no filesystem and wrong for one that
//! has. A browser arrives with its own fonts, a document names a font the system
//! has never seen, and a glyph set compiled into a program cannot answer either.
//! So this reads a TrueType font from bytes, and it is deliberately only what
//! text needs: the head, hhea, maxp, hmtx, cmap and loca/glyf tables, the
//! advance of a glyph, and the outline of one glyph drawn into a coverage map.
//!
//! The format is Apple's TrueType Reference Manual and Microsoft's OpenType
//! specification, tables head, hhea, maxp, hmtx, cmap, loca and glyf. Nothing
//! here is invented: the field offsets are the specification's, and the
//! cross-check against the host's own font library is what says they are right.
//!
//! Kerning is read from the font's own GPOS pair positioning (OpenType
//! specification, chapter on the GPOS table, lookups of type 2 in both formats),
//! because IBM Plex has no `kern` table: its pairs live in GPOS.
//!
//! Deliberately not here: hinting (the bytecode interpreter), colour, variable
//! axes, CFF outlines, and component placement by point matching. A glyph with
//! more points than the fixed buffer holds is refused rather than truncated,
//! because a half-drawn letter is worse than a missing one.

#![cfg_attr(not(test), no_std)]

/// The most points one glyph may have. A Latin letter is ten to forty; a
/// combining mark or an ampersand is a hundred. A glyph over this is refused.
pub const MAX_POINTS: usize = 192;
/// The most contours one glyph may have.
pub const MAX_CONTOURS: usize = 24;
/// The most line segments a flattened glyph may have: every quadratic becomes
/// eight of them.
const MAX_SEGMENTS: usize = 512;
/// How deep a composite may nest: a component of a component. IBM Plex Sans
/// Arabic is one level deep; this is the ceiling, not the expectation.
const MAX_COMPOSITE_DEPTH: u8 = 4;
/// The most components one composite glyph may name.
const MAX_COMPONENTS: usize = 12;

fn be_u16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]))
}

fn be_i16(data: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]))
}

fn be_u32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *data.get(at)?,
        *data.get(at + 1)?,
        *data.get(at + 2)?,
        *data.get(at + 3)?,
    ]))
}

/// A F2Dot14: the fraction in the low fourteen bits, two's complement, so 1.0
/// is 16384.
fn f2dot14(value: i16) -> f32 {
    value as f32 / 16384.0
}

/// Rounds to the nearest whole number, halves away from zero. Core has no
/// f32::round, and a coordinate that rounds toward zero would drift.
fn round(value: f32) -> i32 {
    (value + if value >= 0.0 { 0.5 } else { -0.5 }) as i32
}

/// How many bytes a value record of this format takes: two for each of the
/// eight low bits the specification defines.
fn value_size(format: u16) -> usize {
    let mut bits = format & 0x00ff;
    let mut count = 0;
    while bits != 0 {
        count += (bits & 1) as usize;
        bits >>= 1;
    }
    count * 2
}

/// The x advance a value record carries, if its format has one. The fields come
/// in bit order, so x advance (bit 2) sits after x placement and y placement
/// when those are present.
fn x_advance(data: &[u8], at: usize, format: u16) -> Option<i32> {
    if format & 0x0004 == 0 {
        return None;
    }
    let before = (format & 0x0003).count_ones() as usize;
    Some(be_i16(data, at + before * 2)? as i32)
}

/// Where one table lives in the file.
#[derive(Clone, Copy, Default)]
struct Table {
    offset: usize,
    length: usize,
}

/// A point on a glyph's outline, in font units.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
    /// True for a point the outline passes through, false for a control point
    /// of a quadratic.
    pub on: bool,
}

/// One glyph's outline, in font units, and its bounding box.
pub struct Outline {
    pub contours: usize,
    pub ends: [u16; MAX_CONTOURS],
    pub points: [Point; MAX_POINTS],
    pub count: usize,
    pub bbox: (i32, i32, i32, i32),
}

impl Outline {
    fn empty() -> Outline {
        Outline {
            contours: 0,
            ends: [0; MAX_CONTOURS],
            points: [Point::default(); MAX_POINTS],
            count: 0,
            bbox: (0, 0, 0, 0),
        }
    }

    /// Merges another glyph's outline into this one, scaled by a two-by-two
    /// matrix and moved by an offset. `None` when the merged glyph would not
    /// fit the fixed buffers.
    fn append(
        &mut self,
        other: &Outline,
        matrix: (f32, f32, f32, f32),
        dx: i32,
        dy: i32,
    ) -> Option<()> {
        if self.contours + other.contours > MAX_CONTOURS {
            return None;
        }
        if self.count + other.count > MAX_POINTS {
            return None;
        }
        let (a, b, c, d) = matrix;
        let base = self.count;
        for index in 0..other.count {
            let point = other.points[index];
            let x = a * point.x as f32 + c * point.y as f32;
            let y = b * point.x as f32 + d * point.y as f32;
            self.points[base + index] = Point {
                x: round(x) + dx,
                y: round(y) + dy,
                on: point.on,
            };
        }
        for contour in 0..other.contours {
            self.ends[self.contours + contour] = base as u16 + other.ends[contour];
        }
        self.contours += other.contours;
        self.count = base + other.count;
        Some(())
    }
}

/// A font, borrowed from the bytes it was read out of.
pub struct Font<'a> {
    data: &'a [u8],
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    pub num_glyphs: u16,
    num_h_metrics: u16,
    long_loca: bool,
    hmtx: Table,
    cmap: Table,
    loca: Table,
    glyf: Table,
    gpos: Table,
}

impl<'a> Font<'a> {
    /// Reads the tables a font needs to lay out and draw text. `None` when the
    /// file is not a TrueType font or one of those tables is missing: a font
    /// that cannot say how wide its glyphs are is not a font this can use.
    pub fn parse(data: &'a [u8]) -> Option<Font<'a>> {
        let tag = be_u32(data, 0)?;
        // 0x00010000 is TrueType outlines, 'true' the same thing under its old
        // name. 'OTTO' is CFF outlines, which this does not read.
        if tag != 0x0001_0000 && tag != 0x7472_7565 {
            return None;
        }
        let tables = be_u16(data, 4)? as usize;
        let mut head = Table::default();
        let mut hhea = Table::default();
        let mut maxp = Table::default();
        let mut hmtx = Table::default();
        let mut cmap = Table::default();
        let mut loca = Table::default();
        let mut glyf = Table::default();
        let mut gpos = Table::default();
        for index in 0..tables {
            let record = 12 + index * 16;
            let name = be_u32(data, record)?;
            let table = Table {
                offset: be_u32(data, record + 8)? as usize,
                length: be_u32(data, record + 12)? as usize,
            };
            if table.offset + table.length > data.len() {
                return None;
            }
            match &name.to_be_bytes() {
                b"head" => head = table,
                b"hhea" => hhea = table,
                b"maxp" => maxp = table,
                b"hmtx" => hmtx = table,
                b"cmap" => cmap = table,
                b"loca" => loca = table,
                b"glyf" => glyf = table,
                b"GPOS" => gpos = table,
                _ => {}
            }
        }
        if head.offset == 0 || hhea.offset == 0 || maxp.offset == 0 || hmtx.offset == 0 {
            return None;
        }
        let units_per_em = be_u16(data, head.offset + 18)?;
        let long_loca = be_i16(data, head.offset + 50)? != 0;
        let ascender = be_i16(data, hhea.offset + 4)?;
        let descender = be_i16(data, hhea.offset + 6)?;
        let line_gap = be_i16(data, hhea.offset + 8)?;
        let num_h_metrics = be_u16(data, hhea.offset + 34)?;
        let num_glyphs = be_u16(data, maxp.offset + 4)?;
        if units_per_em == 0 || num_h_metrics == 0 {
            return None;
        }
        Some(Font {
            data,
            units_per_em,
            ascender,
            descender,
            line_gap,
            num_glyphs,
            num_h_metrics,
            long_loca,
            hmtx,
            cmap,
            loca,
            glyf,
            gpos,
        })
    }

    /// How many font units make a line's height at this pixel size: the
    /// ascender, the descender and the line gap, scaled.
    pub fn line_height_px(&self, px: f32) -> f32 {
        let units = self.ascender as i32 - self.descender as i32 + self.line_gap as i32;
        units as f32 * px / self.units_per_em as f32
    }

    /// The glyph a character maps to, through the font's own cmap table.
    pub fn glyph(&self, character: char) -> Option<u16> {
        let code = character as u32;
        if code > 0xffff {
            return None;
        }
        let code = code as u16;
        let count = be_u16(self.data, self.cmap.offset + 2)? as usize;
        // The Unicode BMP subtable, format 4: the one every TrueType font that
        // carries Latin text has. Format 12 would be needed for the planes
        // above the BMP, which this does not claim to read.
        let mut subtable = 0usize;
        for index in 0..count {
            let record = self.cmap.offset + 4 + index * 8;
            let platform = be_u16(self.data, record)?;
            let encoding = be_u16(self.data, record + 2)?;
            let offset = be_u32(self.data, record + 4)? as usize;
            let at = self.cmap.offset + offset;
            let format = be_u16(self.data, at)?;
            if format == 4 && ((platform == 3 && (encoding == 1 || encoding == 10)) || platform == 0) {
                subtable = at;
                break;
            }
        }
        if subtable == 0 {
            return None;
        }
        let segments = be_u16(self.data, subtable + 6)? as usize / 2;
        let ends = subtable + 14;
        let starts = ends + segments * 2 + 2;
        let deltas = starts + segments * 2;
        let ranges = deltas + segments * 2;
        for segment in 0..segments {
            let end = be_u16(self.data, ends + segment * 2)?;
            if code > end {
                continue;
            }
            let start = be_u16(self.data, starts + segment * 2)?;
            if code < start {
                return None;
            }
            let delta = be_i16(self.data, deltas + segment * 2)? as i32;
            let range = be_u16(self.data, ranges + segment * 2)? as usize;
            if range == 0 {
                return Some((code as i32 + delta) as u16);
            }
            let at = ranges + segment * 2 + range + (code - start) as usize * 2;
            let glyph = be_u16(self.data, at)?;
            if glyph == 0 {
                return None;
            }
            return Some(((glyph as i32 + delta) as u16).wrapping_add(0));
        }
        None
    }

    /// The advance of a glyph in font units: how far the pen moves after it.
    pub fn advance(&self, glyph: u16) -> Option<u16> {
        if glyph >= self.num_glyphs {
            return None;
        }
        // The last width in hmtx repeats for every glyph after numberOfHMetrics,
        // which is how a monospaced font stores one width instead of a thousand.
        let index = if glyph < self.num_h_metrics {
            glyph as usize
        } else {
            self.num_h_metrics as usize - 1
        };
        be_u16(self.data, self.hmtx.offset + index * 4)
    }

    /// The advance of a character in pixels at this size, rounded to the pixel
    /// grid the way a text renderer rounds a pen position.
    pub fn advance_px(&self, character: char, px: f32) -> Option<i32> {
        let glyph = self.glyph(character)?;
        let units = self.advance(glyph)? as f32;
        // Rounding, spelled out: core has no f32::round, and a pen position
        // that rounds toward zero would drift a pixel a line.
        let exact = units * px / self.units_per_em as f32;
        Some((exact + if exact >= 0.0 { 0.5 } else { -0.5 }) as i32)
    }

    /// The kerning a pair of glyphs gets from the font's GPOS pair positioning,
    /// in font units. Negative pulls the second glyph toward the first.
    ///
    /// The OpenType specification, GPOS: the script list picks a script and its
    /// default language system, the feature list turns that system's feature
    /// indices into lookups, and only the lookups a `kern` feature names are
    /// consulted. Each such lookup is type 2, pair positioning; its subtables
    /// are tried in order and the first that covers the pair decides it.
    pub fn kerning(&self, left: u16, right: u16) -> i32 {
        let mask = self.kern_lookups();
        if mask == 0 {
            return 0;
        }
        let list = self.gpos.offset + be_u16(self.data, self.gpos.offset + 8).unwrap_or(0) as usize;
        let count = be_u16(self.data, list).unwrap_or(0) as usize;
        let mut total = 0;
        for index in 0..count.min(64) {
            if mask & (1u64 << index) == 0 {
                continue;
            }
            let lookup = list + be_u16(self.data, list + 2 + index * 2).unwrap_or(0) as usize;
            if be_u16(self.data, lookup).unwrap_or(0) != 2 {
                continue;
            }
            let subtables = be_u16(self.data, lookup + 4).unwrap_or(0) as usize;
            for sub in 0..subtables {
                let at = lookup + be_u16(self.data, lookup + 6 + sub * 2).unwrap_or(0) as usize;
                if let Some(value) = self.pair_value(at, left, right) {
                    total += value;
                    break;
                }
            }
        }
        total
    }

    /// The kerning of a pair in pixels at this size, rounded to the pixel grid.
    pub fn kerning_px(&self, left: u16, right: u16, px: f32) -> i32 {
        let units = self.kerning(left, right) as f32;
        let exact = units * px / self.units_per_em as f32;
        (exact + if exact >= 0.0 { 0.5 } else { -0.5 }) as i32
    }

    /// The kerning of two characters, in pixels at this size. Zero when either
    /// has no glyph: a pair cannot be kerned if it cannot be drawn.
    pub fn kerning_char_px(&self, left: char, right: char, px: f32) -> i32 {
        match (self.glyph(left), self.glyph(right)) {
            (Some(left), Some(right)) => self.kerning_px(left, right, px),
            _ => 0,
        }
    }

    /// Which lookups the `kern` feature of the chosen script and language
    /// system names, as a bit per lookup index. Zero when the font has no GPOS
    /// or no such feature.
    /// The lookup indices a feature names, as a bitmask, for the first script
    /// in `script_tags` the font carries.
    fn lookups_for(&self, feature_tag: u32, script_tags: &[u32]) -> u64 {
        if self.gpos.offset == 0 {
            return 0;
        }
        let base = self.gpos.offset;
        let scripts = base + be_u16(self.data, base + 4).unwrap_or(0) as usize;
        let features = base + be_u16(self.data, base + 6).unwrap_or(0) as usize;
        let mut langsys = 0usize;
        for wanted in script_tags.iter() {
            let count = be_u16(self.data, scripts).unwrap_or(0) as usize;
            for index in 0..count {
                let record = scripts + 2 + index * 6;
                if be_u32(self.data, record).unwrap_or(0) != *wanted {
                    continue;
                }
                let script = scripts + be_u16(self.data, record + 4).unwrap_or(0) as usize;
                let default = be_u16(self.data, script).unwrap_or(0) as usize;
                if default != 0 {
                    langsys = script + default;
                    break;
                }
            }
            if langsys != 0 {
                break;
            }
        }
        if langsys == 0 {
            return 0;
        }
        let mut mask = 0u64;
        let indices = be_u16(self.data, langsys + 4).unwrap_or(0) as usize;
        for index in 0..indices {
            let feature = be_u16(self.data, langsys + 6 + index * 2).unwrap_or(0) as usize;
            let record = features + 2 + feature * 6;
            if be_u32(self.data, record).unwrap_or(0) != feature_tag {
                continue;
            }
            let table = features + be_u16(self.data, record + 4).unwrap_or(0) as usize;
            let lookups = be_u16(self.data, table + 2).unwrap_or(0) as usize;
            for lookup in 0..lookups.min(64) {
                let index = be_u16(self.data, table + 4 + lookup * 2).unwrap_or(0) as usize;
                if index < 64 {
                    mask |= 1u64 << index;
                }
            }
        }
        mask
    }

    /// The lookups the `kern` feature names: Latin first, then the default
    /// script, then nothing.
    fn kern_lookups(&self) -> u64 {
        self.lookups_for(0x6b65_726e, &[0x6c61_746e, 0x4446_4c54])
    }

    /// The lookups the `mark` feature names: Arabic first, then Latin, then the
    /// default script.
    fn mark_lookups(&self) -> u64 {
        self.lookups_for(0x6d61_726b, &[0x6172_6162, 0x6c61_746e, 0x4446_4c54])
    }

    /// The lookups the `mkmk` feature names: a mark stacking on a mark.
    fn mkmk_lookups(&self) -> u64 {
        self.lookups_for(0x6d6b_6d6b, &[0x6172_6162, 0x6c61_746e, 0x4446_4c54])
    }

    /// One pair positioning subtable's value for a pair, in font units, or
    /// `None` when the subtable does not cover it.
    fn pair_value(&self, sub: usize, left: u16, right: u16) -> Option<i32> {
        let format = be_u16(self.data, sub)?;
        let coverage = sub + be_u16(self.data, sub + 2)? as usize;
        let first = be_u16(self.data, sub + 4)?;
        let second = be_u16(self.data, sub + 6)?;
        match format {
            // Format 1: a pair set per covered first glyph.
            1 => {
                let sets = be_u16(self.data, sub + 8)? as usize;
                let index = self.coverage_index(coverage, left)? as usize;
                if index >= sets {
                    return None;
                }
                let set = sub + be_u16(self.data, sub + 10 + index * 2)? as usize;
                let pairs = be_u16(self.data, set)? as usize;
                let record = value_size(first) + value_size(second);
                for pair in 0..pairs {
                    let at = set + 2 + pair * (2 + record);
                    if be_u16(self.data, at)? == right {
                        return x_advance(self.data, at + 2, first);
                    }
                }
                None
            }
            // Format 2: a class per glyph, and a matrix of values per class pair.
            2 => {
                let class1 = sub + be_u16(self.data, sub + 8)? as usize;
                let class2 = sub + be_u16(self.data, sub + 10)? as usize;
                let count1 = be_u16(self.data, sub + 12)? as usize;
                let count2 = be_u16(self.data, sub + 14)? as usize;
                self.coverage_index(coverage, left)?;
                let first_class = self.class_of(class1, left) as usize;
                let second_class = self.class_of(class2, right) as usize;
                if first_class >= count1 || second_class >= count2 {
                    return None;
                }
                let record = value_size(first) + value_size(second);
                let at = sub + 16 + (first_class * count2 + second_class) * record;
                x_advance(self.data, at, first)
            }
            _ => None,
        }
    }

    /// Where a glyph sits in a coverage table: the index the pair sets are
    /// keyed by. Format 1 lists the glyphs, format 2 gives ranges.
    fn coverage_index(&self, base: usize, glyph: u16) -> Option<u16> {
        match be_u16(self.data, base)? {
            1 => {
                let count = be_u16(self.data, base + 2)? as usize;
                for index in 0..count {
                    if be_u16(self.data, base + 4 + index * 2)? == glyph {
                        return Some(index as u16);
                    }
                }
                None
            }
            2 => {
                let count = be_u16(self.data, base + 2)? as usize;
                for index in 0..count {
                    let range = base + 4 + index * 6;
                    let start = be_u16(self.data, range)?;
                    let end = be_u16(self.data, range + 2)?;
                    if glyph >= start && glyph <= end {
                        let first = be_u16(self.data, range + 4)?;
                        return Some(first + (glyph - start));
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// A glyph's class from a class definition table. A glyph the table does
    /// not name is class 0, which is what the specification says.
    fn class_of(&self, base: usize, glyph: u16) -> u16 {
        let format = match be_u16(self.data, base) {
            Some(format) => format,
            None => return 0,
        };
        match format {
            1 => {
                let start = be_u16(self.data, base + 2).unwrap_or(0);
                let count = be_u16(self.data, base + 4).unwrap_or(0) as usize;
                if glyph < start || (glyph - start) as usize >= count {
                    return 0;
                }
                be_u16(self.data, base + 6 + (glyph - start) as usize * 2).unwrap_or(0)
            }
            2 => {
                let count = be_u16(self.data, base + 2).unwrap_or(0) as usize;
                for index in 0..count {
                    let range = base + 4 + index * 6;
                    let start = be_u16(self.data, range).unwrap_or(0);
                    let end = be_u16(self.data, range + 2).unwrap_or(0);
                    if glyph >= start && glyph <= end {
                        return be_u16(self.data, range + 4).unwrap_or(0);
                    }
                }
                0
            }
            _ => 0,
        }
    }

    /// The width of a line in pixels at this size, with the font's own kerning
    /// between the glyphs it can kern.
    pub fn measure_kerned_px(&self, text: &str, px: f32) -> i32 {
        let mut total = 0.0f32;
        let mut previous: Option<u16> = None;
        for character in text.chars() {
            let glyph = match self.glyph(character) {
                Some(glyph) => glyph,
                None => continue,
            };
            if let Some(left) = previous {
                total += self.kerning(left, glyph) as f32 * px / self.units_per_em as f32;
            }
            total += self.advance(glyph).unwrap_or(0) as f32 * px / self.units_per_em as f32;
            previous = Some(glyph);
        }
        (total + if total >= 0.0 { 0.5 } else { -0.5 }) as i32
    }

    /// The width of a line in pixels at this size: the sum of its advances.
    pub fn measure_px(&self, text: &str, px: f32) -> i32 {
        let mut total = 0i32;
        for character in text.chars() {
            total += self.advance_px(character, px).unwrap_or(0);
        }
        total
    }

    /// An anchor table's point, in font units. OpenType GPOS, anchor tables:
    /// format 1 is a point, format 2 adds a contour point index, format 3 adds
    /// device tables. The point is the first two fields in all three, and the
    /// rest is hinting this renderer does not do.
    fn anchor(&self, at: usize) -> Option<(i32, i32)> {
        let format = be_u16(self.data, at)?;
        if format == 0 || format > 3 {
            return None;
        }
        Some((
            be_i16(self.data, at + 2)? as i32,
            be_i16(self.data, at + 4)? as i32,
        ))
    }

    /// Where a mark glyph goes when it attaches to a base glyph, in font units,
    /// as an offset from the base glyph's own origin: the base's anchor minus
    /// the mark's, which is the offset that lands the two anchors on the same
    /// point. `None` when the font attaches no such pair.
    ///
    /// OpenType GPOS, lookup type 4, mark-to-base attachment, subtable format
    /// 1: a mark coverage, a base coverage, the number of mark classes, a mark
    /// array of (class, anchor) per mark, and a base array of one anchor per
    /// class per base. The mark's class picks which of the base's anchors is
    /// the one it belongs on.
    pub fn mark_offset(&self, base: u16, mark: u16) -> Option<(i32, i32)> {
        let mask = self.mark_lookups();
        if mask == 0 {
            return None;
        }
        let list = self.gpos.offset + be_u16(self.data, self.gpos.offset + 8)? as usize;
        let count = be_u16(self.data, list)? as usize;
        for index in 0..count.min(64) {
            if mask & (1u64 << index) == 0 {
                continue;
            }
            let lookup = list + be_u16(self.data, list + 2 + index * 2)? as usize;
            if be_u16(self.data, lookup)? != 4 {
                continue;
            }
            let subtables = be_u16(self.data, lookup + 4)? as usize;
            for sub in 0..subtables {
                let at = lookup + be_u16(self.data, lookup + 6 + sub * 2)? as usize;
                if be_u16(self.data, at)? != 1 {
                    continue;
                }
                let mark_coverage = at + be_u16(self.data, at + 2)? as usize;
                let base_coverage = at + be_u16(self.data, at + 4)? as usize;
                let classes = be_u16(self.data, at + 6)? as usize;
                let mark_array = at + be_u16(self.data, at + 8)? as usize;
                let base_array = at + be_u16(self.data, at + 10)? as usize;
                let Some(base_index) = self.coverage_index(base_coverage, base) else {
                    continue;
                };
                let Some(mark_index) = self.coverage_index(mark_coverage, mark) else {
                    continue;
                };
                let record = mark_array + 2 + mark_index as usize * 4;
                let class = be_u16(self.data, record)? as usize;
                let mark_anchor = be_u16(self.data, record + 2)? as usize;
                if class >= classes || mark_anchor == 0 {
                    continue;
                }
                let base_anchor = be_u16(
                    self.data,
                    base_array + 2 + (base_index as usize * classes + class) * 2,
                )? as usize;
                if base_anchor == 0 {
                    continue;
                }
                let mark_xy = self.anchor(mark_array + mark_anchor)?;
                let base_xy = self.anchor(base_array + base_anchor)?;
                return Some((base_xy.0 - mark_xy.0, base_xy.1 - mark_xy.1));
            }
        }
        None
    }

    /// Where a mark goes when it stacks on another mark, in font units, as an
    /// offset from the mark it sits on: that mark's anchor minus this one's.
    /// `None` when the font does not stack the pair.
    ///
    /// OpenType GPOS, lookup type 6, mark-to-mark attachment, subtable format
    /// 1: a mark1 coverage (the mark being placed), a mark2 coverage (the mark
    /// it sits on), the number of mark classes, a mark1 array of (class,
    /// anchor) per mark, and a mark2 array of one anchor per class per mark.
    /// A shadda and a vowel on the same letter is what this is for.
    pub fn mark_mark_offset(&self, mark2: u16, mark1: u16) -> Option<(i32, i32)> {
        let mask = self.mkmk_lookups();
        if mask == 0 {
            return None;
        }
        let list = self.gpos.offset + be_u16(self.data, self.gpos.offset + 8)? as usize;
        let count = be_u16(self.data, list)? as usize;
        for index in 0..count.min(64) {
            if mask & (1u64 << index) == 0 {
                continue;
            }
            let lookup = list + be_u16(self.data, list + 2 + index * 2)? as usize;
            if be_u16(self.data, lookup)? != 6 {
                continue;
            }
            let subtables = be_u16(self.data, lookup + 4)? as usize;
            for sub in 0..subtables {
                let at = lookup + be_u16(self.data, lookup + 6 + sub * 2)? as usize;
                if be_u16(self.data, at)? != 1 {
                    continue;
                }
                let mark1_coverage = at + be_u16(self.data, at + 2)? as usize;
                let mark2_coverage = at + be_u16(self.data, at + 4)? as usize;
                let classes = be_u16(self.data, at + 6)? as usize;
                let mark1_array = at + be_u16(self.data, at + 8)? as usize;
                let mark2_array = at + be_u16(self.data, at + 10)? as usize;
                let Some(mark1_index) = self.coverage_index(mark1_coverage, mark1) else {
                    continue;
                };
                let Some(mark2_index) = self.coverage_index(mark2_coverage, mark2) else {
                    continue;
                };
                let record = mark1_array + 2 + mark1_index as usize * 4;
                let class = be_u16(self.data, record)? as usize;
                let mark1_anchor = be_u16(self.data, record + 2)? as usize;
                if class >= classes || mark1_anchor == 0 {
                    continue;
                }
                let mark2_anchor = be_u16(
                    self.data,
                    mark2_array + 2 + (mark2_index as usize * classes + class) * 2,
                )? as usize;
                if mark2_anchor == 0 {
                    continue;
                }
                let upper = self.anchor(mark1_array + mark1_anchor)?;
                let lower = self.anchor(mark2_array + mark2_anchor)?;
                return Some((lower.0 - upper.0, lower.1 - upper.1));
            }
        }
        None
    }

    fn glyph_data(&self, glyph: u16) -> Option<(usize, usize)> {
        if glyph >= self.num_glyphs {
            return None;
        }
        let index = glyph as usize;
        let (first, second) = if self.long_loca {
            (
                be_u32(self.data, self.loca.offset + index * 4)? as usize,
                be_u32(self.data, self.loca.offset + index * 4 + 4)? as usize,
            )
        } else {
            (
                be_u16(self.data, self.loca.offset + index * 2)? as usize * 2,
                be_u16(self.data, self.loca.offset + index * 2 + 2)? as usize * 2,
            )
        };
        if second <= first {
            // An empty glyph: a space has no outline and is not an error.
            return Some((0, 0));
        }
        let start = self.glyf.offset + first;
        let end = self.glyf.offset + second;
        if end > self.glyf.offset + self.glyf.length || end > self.data.len() {
            return None;
        }
        Some((start, end))
    }

    /// One glyph's outline in font units. `None` when the glyph is empty or
    /// needs more points than the fixed buffers hold.
    ///
    /// A composite glyph - a letter assembled from other glyphs, which is how
    /// IBM Plex Sans Arabic draws every hamza letter and every lam-alef
    /// ligature - is flattened here: each component's outline is read and
    /// merged into the same point list, moved and scaled by the component
    /// record. OpenType specification, `glyf` table, "Composite glyph
    /// description", and the TrueType Reference Manual's `glyf` chapter.
    pub fn outline(&self, glyph: u16) -> Option<Outline> {
        let mut outline = Outline::empty();
        let bbox = self.outline_into(glyph, 0, &mut outline)?;
        outline.bbox = bbox;
        Some(outline)
    }

    /// Appends one glyph's outline to `out` and returns its bounding box.
    fn outline_into(
        &self,
        glyph: u16,
        depth: u8,
        out: &mut Outline,
    ) -> Option<(i32, i32, i32, i32)> {
        let (start, end) = self.glyph_data(glyph)?;
        if end == start {
            return None;
        }
        let contours = be_i16(self.data, start)?;
        if contours > 0 {
            return self.simple_into(start, contours as usize, out);
        }
        if contours < 0 {
            return self.composite_into(start, depth, out);
        }
        None
    }

    /// One glyph's own points, appended to `out`.
    fn simple_into(
        &self,
        start: usize,
        contours: usize,
        out: &mut Outline,
    ) -> Option<(i32, i32, i32, i32)> {
        if contours > MAX_CONTOURS || contours + out.contours > MAX_CONTOURS {
            return None;
        }
        let bbox = (
            be_i16(self.data, start + 2)? as i32,
            be_i16(self.data, start + 4)? as i32,
            be_i16(self.data, start + 6)? as i32,
            be_i16(self.data, start + 8)? as i32,
        );
        let base = out.count;
        let mut at = start + 10;
        let mut total = 0usize;
        for index in 0..contours {
            let end = be_u16(self.data, at + index * 2)?;
            out.ends[out.contours + index] = base as u16 + end;
            total = end as usize + 1;
        }
        if total + base > MAX_POINTS {
            return None;
        }
        at += contours * 2;
        let instructions = be_u16(self.data, at)? as usize;
        at += 2 + instructions;
        // Flags, run-length coded: a flag byte with bit 3 set repeats for the
        // count in the next byte.
        let mut flags = [0u8; MAX_POINTS];
        let mut index = 0usize;
        while index < total {
            let flag = *self.data.get(at)?;
            at += 1;
            flags[index] = flag;
            index += 1;
            if flag & 0x08 != 0 {
                let repeat = *self.data.get(at)? as usize;
                at += 1;
                for _ in 0..repeat {
                    if index >= total {
                        return None;
                    }
                    flags[index] = flag;
                    index += 1;
                }
            }
        }
        // X, then Y: a coordinate is one byte when the flag says so, two when
        // it does not, and unchanged when the flag says "same as the last".
        let mut x = 0i32;
        for index in 0..total {
            let flag = flags[index];
            if flag & 0x02 != 0 {
                let delta = *self.data.get(at)? as i32;
                at += 1;
                x += if flag & 0x10 != 0 { delta } else { -delta };
            } else if flag & 0x10 == 0 {
                x += be_i16(self.data, at)? as i32;
                at += 2;
            }
            out.points[base + index].x = x;
            out.points[base + index].on = flag & 0x01 != 0;
        }
        let mut y = 0i32;
        for index in 0..total {
            let flag = flags[index];
            if flag & 0x04 != 0 {
                let delta = *self.data.get(at)? as i32;
                at += 1;
                y += if flag & 0x20 != 0 { delta } else { -delta };
            } else if flag & 0x20 == 0 {
                y += be_i16(self.data, at)? as i32;
                at += 2;
            }
            out.points[base + index].y = y;
        }
        out.contours += contours;
        out.count = base + total;
        Some(bbox)
    }

    /// A glyph assembled from other glyphs, flattened into `out`.
    ///
    /// The component record: flags, the component's glyph index, then its
    /// placement. ARGS_ARE_XY_VALUES says the placement is an offset; when it
    /// is clear the two arguments are point numbers to match up, which this
    /// refuses by name rather than guessing. The scale flags are one scale,
    /// two scales, or a two-by-two matrix, each in F2Dot14. MORE_COMPONENTS
    /// says another record follows.
    fn composite_into(
        &self,
        start: usize,
        depth: u8,
        out: &mut Outline,
    ) -> Option<(i32, i32, i32, i32)> {
        if depth >= MAX_COMPOSITE_DEPTH {
            return None;
        }
        let bbox = (
            be_i16(self.data, start + 2)? as i32,
            be_i16(self.data, start + 4)? as i32,
            be_i16(self.data, start + 6)? as i32,
            be_i16(self.data, start + 8)? as i32,
        );
        let mut at = start + 10;
        let mut seen = 0usize;
        loop {
            if seen >= MAX_COMPONENTS {
                return None;
            }
            let flags = be_u16(self.data, at)?;
            let index = be_u16(self.data, at + 2)?;
            at += 4;
            // ARGS_ARE_XY_VALUES: bit 1. Clear means point matching.
            if flags & 0x0002 == 0 {
                return None;
            }
            let (dx, dy) = if flags & 0x0001 != 0 {
                let pair = (
                    be_i16(self.data, at)? as i32,
                    be_i16(self.data, at + 2)? as i32,
                );
                at += 4;
                pair
            } else {
                let pair = (
                    *self.data.get(at)? as i8 as i32,
                    *self.data.get(at + 1)? as i8 as i32,
                );
                at += 2;
                pair
            };
            let mut matrix = (1.0f32, 0.0f32, 0.0f32, 1.0f32);
            if flags & 0x0008 != 0 {
                let scale = f2dot14(be_i16(self.data, at)?);
                at += 2;
                matrix = (scale, 0.0, 0.0, scale);
            } else if flags & 0x0040 != 0 {
                let x = f2dot14(be_i16(self.data, at)?);
                let y = f2dot14(be_i16(self.data, at + 2)?);
                at += 4;
                matrix = (x, 0.0, 0.0, y);
            } else if flags & 0x0080 != 0 {
                let a = f2dot14(be_i16(self.data, at)?);
                let b = f2dot14(be_i16(self.data, at + 2)?);
                let c = f2dot14(be_i16(self.data, at + 4)?);
                let d = f2dot14(be_i16(self.data, at + 6)?);
                at += 8;
                matrix = (a, b, c, d);
            }
            let mut component = Outline::empty();
            self.outline_into(index, depth + 1, &mut component)?;
            out.append(&component, matrix, dx, dy)?;
            seen += 1;
            if flags & 0x0020 == 0 {
                break;
            }
        }
        Some(bbox)
    }
}

/// Where a glyph landed in a coverage map, in pixels.
pub struct Ink {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub area: f32,
}

/// Draws a glyph into a coverage map: one byte a pixel, 0 for nothing and 255
/// for a pixel the outline covers entirely.
///
/// The outline is quadratic - TrueType's curves are - so each quadratic is
/// flattened into eight line segments, and the filled region is found by
/// walking scanlines with a winding count, four sub-rows a pixel, with the
/// coverage in x taken from where the crossings fall. No hinting: a hinted
/// glyph is a different glyph at the same size, and matching the host's
/// unhinted render is the comparison this is for.
pub fn rasterise(
    outline: &Outline,
    scale: f32,
    pen_x: f32,
    baseline_y: f32,
    width: usize,
    height: usize,
    coverage: &mut [u8],
) -> Option<Ink> {
    // Flattened segments in pixels: x0, y0, x1, y1.
    let mut segments = [[0f32; 4]; MAX_SEGMENTS];
    let mut count = 0usize;
    let mut first = 0usize;
    for contour in 0..outline.contours {
        let last = outline.ends[contour] as usize;
        let points = &outline.points[first..=last];
        first = last + 1;
        if points.is_empty() {
            continue;
        }
        // TrueType's rule: the contour starts at an on-curve point, or at the
        // midpoint of two control points when the first point is off-curve.
        let start = if points[0].on {
            points[0]
        } else {
            let previous = points[points.len() - 1];
            Point {
                x: (points[0].x + previous.x) / 2,
                y: (points[0].y + previous.y) / 2,
                on: true,
            }
        };
        let mut current = start;
        let mut control: Option<Point> = if points[0].on { None } else { Some(points[0]) };
        let mut index = 1;
        let mut steps = points.len() + 1;
        while steps > 0 {
            steps -= 1;
            let point = points[index % points.len()];
            index += 1;
            if point.on {
                match control.take() {
                    Some(handle) => {
                        count = flatten(current, handle, point, scale, pen_x, baseline_y, &mut segments, count)?;
                    }
                    None => {
                        if count >= MAX_SEGMENTS {
                            return None;
                        }
                        segments[count] = [
                            current.x as f32 * scale + pen_x,
                            baseline_y - current.y as f32 * scale,
                            point.x as f32 * scale + pen_x,
                            baseline_y - point.y as f32 * scale,
                        ];
                        count += 1;
                    }
                }
                current = point;
            } else {
                match control.replace(point) {
                    Some(handle) => {
                        // Two control points in a row: the curve passes through
                        // their midpoint, which is what the format means.
                        let middle = Point {
                            x: (handle.x + point.x) / 2,
                            y: (handle.y + point.y) / 2,
                            on: true,
                        };
                        count = flatten(current, handle, middle, scale, pen_x, baseline_y, &mut segments, count)?;
                        current = middle;
                    }
                    None => {}
                }
            }
        }
        match control.take() {
            Some(handle) => {
                count = flatten(current, handle, start, scale, pen_x, baseline_y, &mut segments, count)?;
            }
            None => {
                if count >= MAX_SEGMENTS {
                    return None;
                }
                segments[count] = [
                    current.x as f32 * scale + pen_x,
                    baseline_y - current.y as f32 * scale,
                    start.x as f32 * scale + pen_x,
                    baseline_y - start.y as f32 * scale,
                ];
                count += 1;
            }
        }
    }
    for byte in coverage[..width * height].iter_mut() {
        *byte = 0;
    }
    // Scanlines: four sub-rows a pixel. A crossing carries the direction of the
    // edge it came from, so the winding number says inside or outside and a
    // glyph with a hole in it - an O, an A - keeps its hole.
    const SUB: usize = 4;
    let mut ink = Ink {
        left: i32::MAX,
        top: i32::MAX,
        right: i32::MIN,
        bottom: i32::MIN,
        area: 0.0,
    };
    let mut crossings: [(f32, i32); MAX_SEGMENTS] = [(0.0, 0); MAX_SEGMENTS];
    for row in 0..height * SUB {
        let y = row as f32 / SUB as f32 + 0.5 / SUB as f32;
        let mut found = 0usize;
        for segment in &segments[..count] {
            let (x0, y0, x1, y1) = (segment[0], segment[1], segment[2], segment[3]);
            if (y0 <= y) == (y1 <= y) {
                continue;
            }
            let t = (y - y0) / (y1 - y0);
            let x = x0 + (x1 - x0) * t;
            if found < MAX_SEGMENTS {
                crossings[found] = (x, if y1 > y0 { 1 } else { -1 });
                found += 1;
            }
        }
        if found == 0 {
            continue;
        }
        // Sorted by x, so the winding can be walked left to right.
        for index in 1..found {
            let mut at = index;
            while at > 0 && crossings[at - 1].0 > crossings[at].0 {
                crossings.swap(at - 1, at);
                at -= 1;
            }
        }
        let pixel_row = row / SUB;
        let mut winding = 0i32;
        for index in 0..found {
            winding += crossings[index].1;
            if winding == 0 {
                continue;
            }
            let next = if index + 1 < found {
                crossings[index + 1].0
            } else {
                width as f32
            };
            let from = crossings[index].0.max(0.0);
            let to = next.min(width as f32);
            if to <= from {
                continue;
            }
            let mut x = from;
            while x < to {
                let pixel = x as usize;
                if pixel >= width {
                    break;
                }
                let edge = ((pixel + 1) as f32).min(to);
                let share = (edge - x) * 255.0 / SUB as f32;
                let cell = &mut coverage[pixel_row * width + pixel];
                *cell = (*cell as f32 + share).min(255.0) as u8;
                x = edge;
            }
        }
    }
    for row in 0..height {
        for column in 0..width {
            let value = coverage[row * width + column];
            if value == 0 {
                continue;
            }
            let (x, y) = (column as i32, row as i32);
            ink.left = ink.left.min(x);
            ink.top = ink.top.min(y);
            ink.right = ink.right.max(x);
            ink.bottom = ink.bottom.max(y);
            ink.area += value as f32 / 255.0;
        }
    }
    if ink.left == i32::MAX {
        return None;
    }
    ink.right += 1;
    ink.bottom += 1;
    Some(ink)
}

fn flatten(
    from: Point,
    control: Point,
    to: Point,
    scale: f32,
    pen_x: f32,
    baseline_y: f32,
    segments: &mut [[f32; 4]; MAX_SEGMENTS],
    count: usize,
) -> Option<usize> {
    const STEPS: usize = 8;
    let mut count = count;
    let mut previous = (
        from.x as f32 * scale + pen_x,
        baseline_y - from.y as f32 * scale,
    );
    for step in 1..=STEPS {
        let t = step as f32 / STEPS as f32;
        let inverse = 1.0 - t;
        let x = inverse * inverse * from.x as f32
            + 2.0 * inverse * t * control.x as f32
            + t * t * to.x as f32;
        let y = inverse * inverse * from.y as f32
            + 2.0 * inverse * t * control.y as f32
            + t * t * to.y as f32;
        let point = (x * scale + pen_x, baseline_y - y * scale);
        if count >= MAX_SEGMENTS {
            return None;
        }
        segments[count] = [previous.0, previous.1, point.0, point.1];
        count += 1;
        previous = point;
    }
    Some(count)
}
