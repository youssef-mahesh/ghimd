//! Arabic: the joining analysis, the four forms, and the glyph each one draws.
//!
//! A Latin letter has one shape. An Arabic letter has up to four, chosen by what
//! it sits next to: isolated, at the end of a word, at the start, and joined on
//! both sides. Which letter joins to which is a property of the character, not
//! of the font - Unicode's Joining_Type, in `joining_table.rs` - and which glyph
//! draws a given form is a property of the font, baked at build time by asking
//! rustybuzz for the letter in the context that produces that form. This module
//! is the first half at run time: walk the logical string, decide each letter's
//! form, and name the glyph.
//!
//! The joining rule, from the Unicode Standard's Arabic shaping chapter: a
//! letter takes the initial form when it joins only to what follows it, the
//! final form when it joins only to what precedes it, the medial form when it
//! joins both ways, and the isolated form when it joins neither. A transparent
//! character - a vowel mark, a shadda - is looked through and never breaks a
//! join. A join-causing character, which is tatweel and the zero-width joiner,
//! joins on both sides the way a dual-joining letter does.
//!
//! What is deliberately not here, named rather than hidden: the only ligature
//! baked is lam-alef, the one the script requires. The face carries no other
//! required ligature - shaping alef-lam-lam-heh gives four glyphs, not one - so
//! there is nothing else to bake for it, and a face that has others would need
//! its `rlig` sequences read the way lam-alef's is. Marks are not this module's
//! work: they are placed by `crate::text`, which holds each one until its letter
//! is drawn and then puts it on the font's own anchors (GPOS types 4 and 6).

use alloc::vec::Vec;

use crate::joining_table::JOINING;

/// U+0600, the first code point the tables cover.
pub const FIRST: u32 = 0x0600;
/// How many code points they cover, from `FIRST`.
pub const COUNT: usize = 256;

include!(concat!(env!("OUT_DIR"), "/arabic.rs"));

/// The lam that joins an alef, and the alefs it joins.
const LAM: char = '\u{0644}';
const ALEFS: [char; 4] = ['\u{0622}', '\u{0623}', '\u{0625}', '\u{0627}'];

/// What a character does at a join, from Unicode's Joining_Type.
#[derive(Clone, Copy, PartialEq)]
pub enum Joining {
    /// U: joins nothing.
    Non,
    /// R: joins the letter before it.
    Right,
    /// L: joins the letter after it.
    Left,
    /// D: joins both.
    Dual,
    /// T: a mark. Looked through, never breaks a join, draws where it stands.
    Transparent,
    /// C: tatweel and the zero-width joiner. Joins both, like a dual letter.
    Causing,
}

/// The four shapes a letter can take. The numbers are the table's stride.
#[derive(Clone, Copy, PartialEq)]
pub enum Form {
    Isolated = 0,
    Final = 1,
    Initial = 2,
    Medial = 3,
}

/// One character of a shaped string: which glyph draws it, and whether the
/// ligature that draws it is already accounted for by the character before.
pub struct Shaped {
    pub character: char,
    /// The glyph the font draws here, or `u16::MAX` when it has none.
    pub glyph: u16,
    /// True for the alef of a lam-alef pair: the ligature is drawn at the lam,
    /// so this character moves the pen not at all and draws nothing.
    pub absorbed: bool,
}

/// Whether a character is one this module shapes: the Arabic block, and the two
/// joiners outside it that change a join.
pub fn is_arabic(character: char) -> bool {
    let code = character as u32;
    (FIRST..FIRST + COUNT as u32).contains(&code) || code == 0x200c || code == 0x200d
}

/// A character's joining type.
pub fn joining(character: char) -> Joining {
    let code = character as u32;
    if code == 0x200d {
        return Joining::Causing;
    }
    if code == 0x200c {
        return Joining::Non;
    }
    if !(FIRST..FIRST + COUNT as u32).contains(&code) {
        return Joining::Non;
    }
    match JOINING[(code - FIRST) as usize] {
        1 => Joining::Right,
        2 => Joining::Left,
        3 => Joining::Dual,
        4 => Joining::Transparent,
        5 => Joining::Causing,
        _ => Joining::Non,
    }
}

/// The glyph a code point draws in one form.
fn glyph_for(character: char, form: Form) -> u16 {
    let code = character as u32;
    if !(FIRST..FIRST + COUNT as u32).contains(&code) {
        return u16::MAX;
    }
    GLYPHS[(code - FIRST) as usize * 4 + form as usize]
}

/// Shapes one string: one entry per character, in logical order.
///
/// The order is logical, not visual: a join is a fact about the word, so it is
/// decided before bidi moves anything. The caller puts the entries in visual
/// order afterwards, which is why a right-to-left word comes out joined and
/// running the right way.
pub fn shape(text: &str) -> Vec<Shaped> {
    let characters: Vec<char> = text.chars().collect();
    let kinds: Vec<Joining> = characters.iter().map(|character| joining(*character)).collect();
    let mut out: Vec<Shaped> = characters
        .iter()
        .map(|character| Shaped {
            character: *character,
            glyph: u16::MAX,
            absorbed: false,
        })
        .collect();

    for index in 0..characters.len() {
        if kinds[index] == Joining::Transparent {
            // A mark keeps the isolated shape and joins nothing; the letters
            // either side of it still see each other.
            out[index].glyph = glyph_for(characters[index], Form::Isolated);
            continue;
        }
        let previous = neighbour(&kinds, index, false);
        let next = neighbour(&kinds, index, true);
        let joins_previous = matches!(
            previous,
            Some(Joining::Dual) | Some(Joining::Left) | Some(Joining::Causing)
        );
        let joins_next = matches!(
            next,
            Some(Joining::Dual) | Some(Joining::Right) | Some(Joining::Causing)
        );
        let form = match (joins_previous, joins_next) {
            (false, false) => Form::Isolated,
            (true, false) => Form::Final,
            (false, true) => Form::Initial,
            (true, true) => Form::Medial,
        };
        out[index].glyph = glyph_for(characters[index], form);

        // Lam followed by an alef is one glyph, not two letters: the script
        // requires it, and the font carries it. The ligature takes the final
        // shape when something joins it in front and the isolated shape
        // otherwise, and the alef that follows is drawn by nobody.
        if characters[index] == LAM && form != Form::Isolated {
            if let Some(next_index) = next_significant(&kinds, index) {
                if let Some(alef) = ALEFS.iter().position(|alef| *alef == characters[next_index]) {
                    let ligature = LAM_ALEF[alef * 2 + if joins_previous { 1 } else { 0 }];
                    if ligature != u16::MAX {
                        out[index].glyph = ligature;
                        out[next_index].absorbed = true;
                    }
                }
            }
        }
    }
    out
}

/// The joining type of the nearest character that is not a transparent mark.
fn neighbour(kinds: &[Joining], index: usize, forward: bool) -> Option<Joining> {
    let mut at = index;
    loop {
        at = if forward {
            at.checked_add(1)?
        } else {
            at.checked_sub(1)?
        };
        let kind = *kinds.get(at)?;
        if kind != Joining::Transparent {
            return Some(kind);
        }
    }
}

/// The index of the nearest character that is not a transparent mark, looking
/// forward.
fn next_significant(kinds: &[Joining], index: usize) -> Option<usize> {
    let mut at = index;
    loop {
        at = at.checked_add(1)?;
        let kind = *kinds.get(at)?;
        if kind != Joining::Transparent {
            return Some(at);
        }
    }
}
