# ADR 0008: Arabic is shaped at build time, and the kernel carries no shaper

- **Status:** accepted
- **Date:** 2 January 2027
- **Decision owner:** Youssef Mahesh (copyright holder)
- **Applies to:** `youssef-mahesh/ghimd` - `crates/type/build.rs`, `crates/type/src/arabic.rs`,
  `crates/type/src/joining_table.rs`, `crates/font`, and the face in `assets/fonts`.
- **Supersedes:** the plan recorded on 1 January that Arabic would be shaped at run
  time with harfrust, and the font parsed with skrifa. Neither is in the tree.

## Context

Arabic cannot be drawn one glyph per code point. A letter's shape depends on what it
sits next to: isolated, at the end of a word, at the start, or joined on both sides.
Two of those four shapes are often the same glyph, but the choice is real, and lam
followed by an alef is not two letters at all - it is one glyph the script requires.

There are two places to make that choice.

**At run time.** A shaper walks the string, classifies each character's joining type,
applies the font's GSUB lookups for the form each letter takes, and hands back glyph
numbers. This is what HarfBuzz, harfrust and rustybuzz do. It is the general answer:
it also covers Devanagari, Thai, Khmer, contextual alternates, and every script whose
shaping is a program rather than a table.

**At build time.** The same library is run on the build machine, once, over the
Arabic block. For each letter the build asks for each form by putting the letter in a
context that makes the font choose it, and writes down the glyph number it gets back.
At run time the kernel only does the joining analysis - a table lookup per character -
and picks the form that analysis names.

The cost of the second approach is that the glyph numbers are baked and the shapes
are not computed: whatever context the build did not ask for cannot be drawn. The
cost of the first is that the kernel carries a shaper, and with it an allocator-sized
dependency, in a system whose whole text stack exists because a kernel cannot afford
a rasteriser.

## The measurement that decided it

The four-forms table is not free, and it is not per font - it is per size, because
the atlas is rasterised per size. Measured with fontTools over the font's own glyph
bounding boxes for every code point in U+0600..U+06FF that the face carries (252 of
them), four forms each:

| size | one form | four forms |
|------|---------:|-----------:|
| 12 px | 14.6 KiB | 57 KiB |
| 16 px | 25.6 KiB | 100 KiB |
| 24 px | 54.9 KiB | 215 KiB |
| 32 px | 97.0 KiB | 379 KiB |
| 48 px | 214 KiB | 836 KiB |
| 64 px | 377 KiB | 1.5 MiB |

A page picks its sizes freely, and the atlas carries fifteen rungs from 12 to 64 px.
Baking four forms at every rung is several megabytes for one script.

The whole font file is **237 KiB**, and its outlines answer every size at once: one
copy, rasterised at run time by the rasteriser `crates/font` already had for Latin
text above the file threshold. So the second approach costs one font and a table of
1024 glyph numbers (2 KiB), and covers every size the page can ask for.

## Decision

Arabic is shaped at build time, by **rustybuzz** - HarfBuzz's port, MIT - which was
already this crate's build dependency for the Latin pair kerning. The build writes
the glyph number for each code point in each of its four forms, and the four lam-alef
ligatures, into `$OUT_DIR/arabic.rs`. At run time `crates/type/src/arabic.rs` decides
each letter's form from Unicode's Joining_Type and hands back a glyph number; the
outline comes from the face, rasterised at the size asked for.

The kernel carries no shaper, and `crates/type/src/text.rs` says so where the work
happens rather than in a comment somewhere else.

## What this cannot do, recorded so nobody reads "shaping is solved"

Build-time tables work for Arabic because its joining forms are a fixed, small set
that a table can name. **They do not generalise.** Devanagari, Thai, Khmer, Tibetan
and the rest reorder and substitute by rule, not by table, and the day this browser is
expected to render one of them harfrust stops being optional and becomes the only way
forward. Arabic is the script that fits this shape; it is not evidence that shaping is
a solved problem here.

What is left, after measuring each of the three things this section first listed as
debt. Two of them turned out not to exist in this face, and the measurement is the
answer rather than an omission:

- **GPOS mark attachment** - done. Mark-to-base (lookup type 4) and mark-to-mark
  (type 6) are read in `crates/font`, and the drawn mark agrees with the font's own
  anchors to the pixel (prog/browser/page/marks-probe.html).
- **Cursive attachment** - nothing to do on this face. IBM Plex Sans Arabic has
  **zero** GPOS lookups of type 3 (`fontTools` over the font's LookupList), so there
  are no entry and exit anchors to connect: its joined letters meet because the
  outlines are cut to meet. Measured rather than assumed - in a two-letter joined
  word the baseline stroke is one continuous run of 30 px with no gap. A face that
  joins by anchors would need type 3 read; this one does not, and a page that brings
  such a face would say so here.
- **Other required ligatures** - none in this face. Shaping alef-lam-lam-heh with
  the same rustybuzz the build uses gives **four glyphs, not one**; the face carries
  no Allah ligature. It does carry `uniFDF2`, which is the ligature for the single
  character U+FDF2, not a sequence substitution. So there is nothing to bake.
- **Four marks wait.** A stack deeper than four is drawn at the pen and named on the
  serial line; Arabic stacks two or three.

## The cross-check this system now uses twice

The joining analysis reads **Unicode's** Joining_Type, transcribed from
`DerivedJoiningType-16.0.0.txt` (2024-04-30) into `crates/type/src/joining_table.rs`.
The glyph numbers come from **the font's** GSUB. Two independent sources for the same
fact, so the build checks them against each other: every code point Unicode calls
dual-joining must have four distinct shapes in the font, and where it does not, the
build prints the code point and what disagreed instead of letting one silently win.

Two sources of truth that must agree, and a named list when they do not, is the shape
the rest of this system should use for anything it believes twice - the program image
hash printed by both `build.sh` and the kernel, the ABI check at boot, and the font
fingerprint at install are the same idea.

## Consequences

- `assets/fonts` carries IBM Plex Sans Arabic Regular 1.005 (SIL OFL 1.1, the same
  `OFL.txt`, the same reserved name), 237 KiB, and the program image grew by about
  that much.
- `crates/font` now reads composite glyphs, because the face draws every hamza letter
  and every lam-alef ligature as one. Checked against fontTools in
  `crates/font/tests/host.rs`.
- The bake shapes once per font **file** rather than once per style: glyph numbers,
  advances and kerns are in font units and do not depend on the size. 26 styles share
  5 files; the bake went from over 115 s to 20 s with identical output, which the
  byte-identical index frame checks.
- The font's bytes are fingerprinted at install, so a copy that drifted from the one
  the glyph numbers were baked from is refused instead of drawing the wrong letters.
- If a run-time shaper is ever wanted, the shape of the change is known: the table
  becomes a fallback, `arabic.rs`'s joining analysis stays, and harfrust takes over
  glyph selection. Nothing here has to be undone to do it.
