//! 書体の寸法の型。

use super::*;

/// OS/2 の PANOSE のうち、使う三つ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Panose {
    /// bFamilyType。
    pub family: u8,
    /// bSerifStyle。
    pub serif: u8,
    /// bProportion。
    pub proportion: u8,
}

/// OS/2 の文字の範囲。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct CharRange {
    /// usFirstCharIndex。
    pub first: u16,
    /// usLastCharIndex。
    pub last: u16,
}

/// GetOutlineTextMetricsA の寸法の欄 (em の単位のまま)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutlineUnits {
    /// OS/2 の PANOSE の 10 バイト。
    pub panose: [u8; 10],
    /// OS/2 の fsType。
    pub embedding: u16,
    /// OS/2 の fsSelection。
    pub selection: u16,
    /// hhea の caretSlopeRise・caretSlopeRun。
    pub slope: [i16; 2],
    /// post の italicAngle (16.16 の度)。
    pub italic_angle: u32,
    /// OS/2 の sTypoAscender・sTypoDescender・sTypoLineGap。
    pub typo: [i16; 3],
    /// head の xMin・yMin・xMax・yMax。
    pub bounds: [i16; 4],
    /// hhea の ascender・descender・lineGap。
    pub mac: [i16; 3],
    /// head の lowestRecPPEM。
    pub lowest_ppem: u16,
    /// OS/2 の下付き (大きさの x・y、ずれの x・y)。
    pub subscript: [i16; 4],
    /// OS/2 の上付き (大きさの x・y、ずれの x・y)。
    pub superscript: [i16; 4],
    /// OS/2 の取り消し線の太さと位置。
    pub strikeout: [i16; 2],
    /// post の下線の位置と太さ。
    pub underline: [i16; 2],
}

/// 名前表の (3, 1) の綴り一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spelling {
    /// 言語。
    pub language: u16,
    /// 名前の番号 (1 はファミリ、2 は形、3 は識別、4 は全体)。
    pub id: u16,
    /// 綴り。
    pub units: Vec<u16>,
}
