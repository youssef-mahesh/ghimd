// The Arabic block's joining types, one byte a code point, U+0600 to U+06FF.
//
// Transcribed from the Unicode Character Database's derived property file,
// `DerivedJoiningType-16.0.0.txt` (Unicode 16.0.0, 2024-04-30), which is what
// ArabicShaping.txt's Joining_Type resolves to once the transparent marks are
// derived from their general category. The values are facts about Unicode, not
// code from it: each code point is written down as the letter it is, and the
// file's own line is named here so the table can be checked against it.
//
// The codes, in the order the file spells them:
//
// | code | Joining_Type | what it does |
// |------|--------------|--------------|
// | 0    | U            | does not join |
// | 1    | R            | joins to the letter before it |
// | 2    | L            | joins to the letter after it |
// | 3    | D            | joins to both |
// | 4    | T            | transparent: a mark, joins nothing and breaks nothing |
// | 5    | C            | join-causing: tatweel, and the zero-width joiner |
//
// Two characters outside the block matter and are handled in `arabic.rs`
// rather than here: U+200D ZERO WIDTH JOINER (C) and U+200C ZERO WIDTH
// NON-JOINER (U).

/// One byte per code point from U+0600, in `JoiningType` order.
pub static JOINING: [u8; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 4, 0, 0, 0,
    3, 0, 1, 1, 1, 1, 3, 1, 3, 1, 3, 3, 3, 3, 3, 1,
    1, 1, 1, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    5, 3, 3, 3, 3, 3, 3, 3, 1, 3, 3, 4, 4, 4, 4, 4,
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
    4, 1, 1, 1, 0, 1, 1, 1, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    1, 3, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1,
    3, 3, 1, 1, 0, 1, 4, 4, 4, 4, 4, 4, 4, 0, 0, 4,
    4, 4, 4, 4, 4, 0, 0, 4, 4, 0, 4, 4, 4, 4, 1, 1,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 3,
];
