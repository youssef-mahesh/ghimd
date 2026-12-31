//! Build-time font rasteriser.
//!
//! A kernel with no allocator cannot carry a TrueType rasteriser, so the
//! typeface is rasterised here, on the build machine, into an antialiased
//! 8-bit coverage atlas that the kernel embeds with `include_bytes!`.
//!
//! What gets baked, per style:
//!
//! * the glyph bitmaps, antialiased, packed into one page;
//! * each glyph's bearing and advance, in 26.6 fixed point;
//! * the kern pairs, taken from the font's own GPOS table by shaping every
//!   ASCII pair and subtracting the two single-glyph advances. That is the
//!   only way to get Plex's real kerning: it has no legacy `kern` table.
//!
//! The output is `$OUT_DIR/fonts.rs`, included by `src/atlas.rs`.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

/// ASCII, which is every character this kernel can currently type.
const ASCII_FIRST: u32 = 0x20;
const ASCII_LAST: u32 = 0x7e;
const ASCII_COUNT: usize = (ASCII_LAST - ASCII_FIRST + 1) as usize;

/// Characters outside ASCII the interface uses: the middot, the bullet, the
/// ellipsis, the em dash, the multiplication sign, the degree sign and four
/// arrows. They follow ASCII in the glyph table.
const EXTRA: [char; 10] = [
    '\u{00b7}', '\u{2022}', '\u{2026}', '\u{2014}', '\u{00d7}', '\u{2190}', '\u{2191}', '\u{2192}',
    '\u{2193}', '\u{00b0}',
];
const SLOTS: usize = ASCII_COUNT + EXTRA.len();

/// Page width for every atlas. Six pages of at most 512x256 keep the embedded
/// total under 400 KiB.
const PAGE_WIDTH: usize = 512;

struct Style {
    /// Field name of the generated `Face` constant.
    ident: &'static str,
    file: &'static str,
    size_px: f32,
    /// The CSS weight this face is baked for. The page asks for a weight and a
    /// size; a face answers both, or the nearest one that exists.
    weight: u16,
}

const STYLES: [Style; 26] = [
    Style { ident: "SANS_12", file: "IBMPlexSans-Regular.ttf", size_px: 12.0, weight: 400 },
    Style { ident: "SANS_15", file: "IBMPlexSans-Regular.ttf", size_px: 15.0, weight: 400 },
    Style { ident: "SANS_17", file: "IBMPlexSans-Medium.ttf", size_px: 17.0, weight: 400 },
    Style { ident: "SANS_22", file: "IBMPlexSans-SemiBold.ttf", size_px: 22.0, weight: 400 },
    // A window's title. The scale had no step above 22, so a title and the
    // caption under it were the same rank once the contrast floor pushed both
    // toward white; hierarchy belongs in the type, not in a colour the floor
    // forbids.
    Style { ident: "SANS_28", file: "IBMPlexSans-SemiBold.ttf", size_px: 28.0, weight: 400 },
    Style { ident: "SANS_13", file: "IBMPlexSans-Regular.ttf", size_px: 13.0, weight: 400 },
    Style { ident: "SANS_14", file: "IBMPlexSans-Regular.ttf", size_px: 14.0, weight: 400 },
    Style { ident: "SANS_16", file: "IBMPlexSans-Regular.ttf", size_px: 16.0, weight: 400 },
    Style { ident: "SANS_18", file: "IBMPlexSans-Regular.ttf", size_px: 18.0, weight: 400 },
    Style { ident: "SANS_20", file: "IBMPlexSans-Regular.ttf", size_px: 20.0, weight: 400 },
    Style { ident: "SANS_24", file: "IBMPlexSans-Regular.ttf", size_px: 24.0, weight: 400 },
    Style { ident: "SANS_32", file: "IBMPlexSans-Regular.ttf", size_px: 32.0, weight: 400 },
    Style { ident: "SANS_36", file: "IBMPlexSans-Regular.ttf", size_px: 36.0, weight: 400 },
    Style { ident: "SANS_48", file: "IBMPlexSans-Regular.ttf", size_px: 48.0, weight: 400 },
    Style { ident: "SANS_64", file: "IBMPlexSans-Regular.ttf", size_px: 64.0, weight: 400 },
    Style { ident: "MONO_11", file: "IBMPlexMono-Regular.ttf", size_px: 11.0, weight: 400 },
    Style { ident: "MONO_13", file: "IBMPlexMono-Medium.ttf", size_px: 13.0, weight: 400 },

    // The weights his page actually asks for. IBM Plex Sans ships Thin 100 to
    // Bold 700 and has no ExtraBold, so `font-extrabold: 800` resolves to Bold
    // 700 - the family's own answer rather than a substitution. Baked only
    // where the page uses them, because an atlas face costs roughly its size
    // squared: the 64 px Bold alone is about 175 KiB.
    Style { ident: "SANS_64_BOLD", file: "IBMPlexSans-Bold.ttf", size_px: 64.0, weight: 700 },
    Style { ident: "SANS_48_BOLD", file: "IBMPlexSans-Bold.ttf", size_px: 48.0, weight: 700 },
    Style { ident: "SANS_18_SEMI", file: "IBMPlexSans-SemiBold.ttf", size_px: 18.0, weight: 600 },
    Style { ident: "SANS_16_SEMI", file: "IBMPlexSans-SemiBold.ttf", size_px: 16.0, weight: 600 },
    Style { ident: "SANS_15_SEMI", file: "IBMPlexSans-SemiBold.ttf", size_px: 15.0, weight: 600 },
    Style { ident: "SANS_14_SEMI", file: "IBMPlexSans-SemiBold.ttf", size_px: 14.0, weight: 600 },
    Style { ident: "SANS_13_SEMI", file: "IBMPlexSans-SemiBold.ttf", size_px: 13.0, weight: 600 },
    Style { ident: "SANS_18_MED", file: "IBMPlexSans-Medium.ttf", size_px: 18.0, weight: 500 },
    Style { ident: "SANS_15_MED", file: "IBMPlexSans-Medium.ttf", size_px: 15.0, weight: 500 },
];

/// A glyph as the kernel sees it: where its coverage lives in the page, where
/// it sits relative to the pen, and how far the pen moves after it.
struct Glyph {
    width: u8,
    height: u8,
    bearing_x: i8,
    bearing_y: i8,
    advance: i16,
    atlas_x: u16,
    atlas_y: u16,
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/fonts");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));

    let mut generated = String::new();
    let mut weighted: Vec<(f32, u16, String)> = Vec::new();
    generated.push_str("// Generated by build.rs from assets/fonts. Do not edit.\n\n");

    for style in STYLES.iter() {
        let path = manifest.join("../../assets/fonts").join(style.file);
        let bytes = fs::read(&path).unwrap_or_else(|_| panic!("cannot read {}", path.display()));

        let font = fontdue::Font::from_bytes(bytes.as_slice(), fontdue::FontSettings::default())
            .unwrap_or_else(|error| panic!("{}: {}", style.file, error));
        let face = rustybuzz::Face::from_slice(bytes.as_slice(), 0)
            .unwrap_or_else(|| panic!("{}: rustybuzz cannot parse it", style.file));

        let upem = face.units_per_em() as f32;
        let scale = style.size_px / upem;

        let mut glyphs: Vec<Glyph> = Vec::with_capacity(SLOTS);
        let mut bitmaps: Vec<(usize, usize, Vec<u8>)> = Vec::with_capacity(SLOTS);

        for slot in 0..SLOTS {
            let character = slot_character(slot);
            let (glyph_id, advance_units) = measure(&face, character);
            let (metrics, coverage) = font.rasterize_indexed(glyph_id as u16, style.size_px);

            let advance = (advance_units * scale * 64.0).round() as i32;
            glyphs.push(Glyph {
                width: metrics.width.min(255) as u8,
                height: metrics.height.min(255) as u8,
                bearing_x: metrics.xmin.clamp(-128, 127) as i8,
                bearing_y: metrics.ymin.clamp(-128, 127) as i8,
                advance: advance.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                atlas_x: 0,
                atlas_y: 0,
            });
            bitmaps.push((metrics.width, metrics.height, coverage));
        }

        // Shelf packing: walk left to right, drop to a new shelf when the row
        // is full. Glyphs are visited in code order, which keeps the page
        // predictable to look at when debugging.
        let mut atlas_x = 0usize;
        let mut atlas_y = 0usize;
        let mut shelf_height = 0usize;
        for (glyph, (width, height, _)) in glyphs.iter_mut().zip(bitmaps.iter()) {
            if *width == 0 || *height == 0 {
                continue;
            }
            if atlas_x + *width > PAGE_WIDTH {
                atlas_x = 0;
                atlas_y += shelf_height + 1;
                shelf_height = 0;
            }
            glyph.atlas_x = atlas_x as u16;
            glyph.atlas_y = atlas_y as u16;
            atlas_x += *width + 1;
            shelf_height = shelf_height.max(*height);
        }
        let used_height = atlas_y + shelf_height;
        /* Rounded up to a whole number of rows, not to a power of two. A page
         * whose glyphs fill 200 rows used to take 256, and the 48 px Bold face
         * alone cost 256 KiB that way; the power of two bought nothing except
         * an address mask nothing here uses. */
        let atlas_height = ((used_height + 15) / 16) * 16;

        let mut page = vec![0u8; PAGE_WIDTH * atlas_height];
        for (glyph, (width, height, coverage)) in glyphs.iter().zip(bitmaps.iter()) {
            for row in 0..*height {
                let destination = (glyph.atlas_y as usize + row) * PAGE_WIDTH + glyph.atlas_x as usize;
                let source = row * *width;
                page[destination..destination + *width]
                    .copy_from_slice(&coverage[source..source + *width]);
            }
        }

        // Kerning: shape the pair, subtract the two single advances. A pair
        // that comes back as anything other than two glyphs (a ligature, say)
        // contributes no kern, because the renderer draws character by
        // character and would never produce that ligature.
        let mut kerning = vec![0i8; ASCII_COUNT * ASCII_COUNT];
        for left in 0..ASCII_COUNT {
            let a = (ASCII_FIRST as u8 + left as u8) as char;
            let (single_a, _) = shape(&face, a);
            for right in 0..ASCII_COUNT {
                let b = (ASCII_FIRST as u8 + right as u8) as char;
                let (pair, glyphs) = shape_pair(&face, a, b);
                if glyphs != 2 {
                    continue;
                }
                let (single_b, _) = shape(&face, b);
                let kern_px = (pair - single_a - single_b) * scale;
                // Eighths of a pixel: fine enough for 12 px text, coarse
                // enough to fit in a byte.
                let eighths = (kern_px * 8.0).round();
                kerning[left * ASCII_COUNT + right] = eighths.clamp(-127.0, 127.0) as i8;
            }
        }

        let binary_name = format!("{}.bin", style.ident.to_lowercase());
        fs::write(out_dir.join(&binary_name), &page).expect("write atlas");

        let ascent = (face.ascender() as f32 * scale * 64.0).round() as i32;
        let descent = (-face.descender() as f32 * scale * 64.0).round() as i32;
        let line_gap = (face.line_gap() as f32 * scale * 64.0).round() as i32;

        writeln!(generated, "pub static {}: Face = Face {{", style.ident).unwrap();
        writeln!(generated, "    name: \"{} {}\",", style.file, style.size_px).unwrap();
        writeln!(generated, "    size_px: {},", style.size_px as u32).unwrap();
        writeln!(generated, "    atlas_width: {},", PAGE_WIDTH).unwrap();
        writeln!(generated, "    atlas_height: {},", atlas_height).unwrap();
        writeln!(
            generated,
            "    data: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{}\")),",
            binary_name
        )
        .unwrap();
        writeln!(generated, "    ascent: {},", ascent).unwrap();
        writeln!(generated, "    descent: {},", descent).unwrap();
        writeln!(generated, "    line_height: {},", ascent + descent + line_gap).unwrap();
        writeln!(generated, "    glyphs: &[").unwrap();
        for glyph in glyphs.iter() {
            writeln!(
                generated,
                "        Glyph {{ width: {}, height: {}, bearing_x: {}, bearing_y: {}, advance: {}, atlas_x: {}, atlas_y: {} }},",
                glyph.width,
                glyph.height,
                glyph.bearing_x,
                glyph.bearing_y,
                glyph.advance,
                glyph.atlas_x,
                glyph.atlas_y
            )
            .unwrap();
        }
        writeln!(generated, "    ],").unwrap();
        writeln!(generated, "    kerning: &[").unwrap();
        for row in 0..ASCII_COUNT {
            let line: Vec<String> = kerning[row * ASCII_COUNT..(row + 1) * ASCII_COUNT]
                .iter()
                .map(|value| value.to_string())
                .collect();
            writeln!(generated, "        {},", line.join(",")).unwrap();
        }
        writeln!(generated, "    ],").unwrap();
        writeln!(generated, "}};\n").unwrap();
        weighted.push((style.size_px, style.weight, style.ident.to_string()));

        eprintln!(
            "atlas {}: {}x{}, {} glyphs, ascent {}, descent {}",
            style.ident, PAGE_WIDTH, atlas_height, SLOTS, ascent, descent
        );
    }

    // What exists, for a lookup that has to answer a (size, weight) pair the
    // page asked for with the nearest face that was baked.
    writeln!(generated, "/// Every baked face, by the size and weight it answers.").unwrap();
    writeln!(generated, "pub static WEIGHTED: [(i32, u16, &Face); {}] = [", weighted.len()).unwrap();
    for (size, weight, ident) in weighted.iter() {
        writeln!(generated, "    ({}, {}, &{}),", *size as i32, weight, ident).unwrap();
    }
    writeln!(generated, "];").unwrap();

    fs::write(out_dir.join("fonts.rs"), generated).expect("write fonts.rs");
}

fn slot_character(slot: usize) -> char {
    if slot < ASCII_COUNT {
        char::from_u32(ASCII_FIRST + slot as u32).unwrap()
    } else {
        EXTRA[slot - ASCII_COUNT]
    }
}

/// The glyph id a character maps to, and its advance in font units.
fn measure(face: &rustybuzz::Face, character: char) -> (u16, f32) {
    let (advance, _) = shape(face, character);
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(character.encode_utf8(&mut [0u8; 4]));
    let shaped = rustybuzz::shape(face, &[], buffer);
    (shaped.glyph_infos()[0].glyph_id as u16, advance)
}

/// Total advance of one character, in font units, and how many glyphs it
/// shaped to.
fn shape(face: &rustybuzz::Face, character: char) -> (f32, usize) {
    shape_pair(face, character, '\0')
}

/// Total advance of a two-character string, in font units, with the number of
/// glyphs it shaped to.
fn shape_pair(face: &rustybuzz::Face, a: char, b: char) -> (f32, usize) {
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    let mut utf8 = String::new();
    utf8.push(a);
    if b != '\0' {
        utf8.push(b);
    }
    buffer.push_str(&utf8);
    let shaped = rustybuzz::shape(face, &[], buffer);
    let advance: i32 = shaped.glyph_positions().iter().map(|p| p.x_advance).sum();
    (advance as f32, shaped.glyph_infos().len())
}
