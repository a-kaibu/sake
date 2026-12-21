//! 機械のフォントのファイル (C:\Windows\Fonts の TrueType と TrueType の集まり) の面の読み出し。
//!
//! 一つのファイルは TrueType (目録が頭) か TrueType の集まり (`ttcf`、面ごとの目録の位置の表) で、
//! 面ごとに名前 1 (ファミリ) の全ての言語の綴り・文字の対応 (cmap)・寸法の欄 (head・OS/2・post)・送り幅 (hhea と hmtx)
//! を読む。OpenType の仕様 (Microsoft Learn の TTC の見出し・head・OS/2・post・hhea・hmtx) に従う。

use super::ttf::{Reader, character_map, tables_at};
use std::rc::Rc;

/// OS/2 の PANOSE の初めの二つ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Panose {
    /// bFamilyType。
    pub family: u8,
    /// bSerifStyle。
    pub serif: u8,
}

/// OS/2 の文字の範囲。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

/// 一つの面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    /// 名前 1 (ファミリ) の (3, 1) の全ての言語の綴り (名前表の順、重なりは一つ)。
    pub names: Vec<Vec<u16>>,
    /// 英語 (0x409) の名前 1。無ければ空。
    pub english: Vec<u16>,
    /// 文字の対応 (Unicode の符号位置からグリフの番号、符号位置の順)。
    pub cmap: Vec<(u32, u16)>,
    /// em の単位 (head の unitsPerEm)。
    pub upm: u16,
    /// 行の高さ (OS/2 の usWinAscent + usWinDescent)。
    pub win_line: u32,
    /// 行の上の高さ (OS/2 の usWinAscent)。
    pub win_ascent: u16,
    /// 平均の幅 (OS/2 の xAvgCharWidth)。
    pub average_width: i16,
    /// 全てのグリフの外枠の幅 (head の xMax - xMin)。
    pub box_width: i32,
    /// 太さ (OS/2 の usWeightClass)。
    pub weight: u16,
    /// PANOSE の bFamilyType と bSerifStyle。
    pub panose: Panose,
    /// 等幅 (post の isFixedPitch が 0 でない) か。
    pub fixed_pitch: bool,
    /// 文字の範囲 (OS/2 の usFirstCharIndex と usLastCharIndex)。
    pub char_range: CharRange,
    /// グリフの送り幅 (hmtx の advanceWidth、hhea の numberOfHMetrics の数。後ろのグリフは最後の値)。
    pub advances: Vec<u16>,
    /// GetOutlineTextMetricsA の寸法の欄。
    pub outline: OutlineUnits,
    /// 名前表の (3, 1) の番号 1 から 4 の綴り。
    pub spellings: Vec<Spelling>,
}

impl Face {
    /// 行の高さ (usWinAscent + usWinDescent) が em の単位と同じか (正の lfHeight の大きさが em の画素の数と同じになる)。
    ///
    /// # 契約
    /// - 後: usWinAscent + usWinDescent = unitsPerEm なら真 @test(the_pgothic_dialog_font_has_measured_base_units)
    #[must_use]
    pub fn line_is_em(&self) -> bool {
        self.win_line == u32::from(self.upm)
    }
}

/// 一つのフォントのファイル: 中身と面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFile {
    /// 面 (TTC の目録の順)。
    pub faces: Vec<Face>,
    /// 中身 (グリフの輪郭は使うときに読む)。
    pub(super) bytes: Rc<[u8]>,
}

/// TTC の見出しの印。
const TTC_TAG: u32 = u32::from_be_bytes(*b"ttcf");

/// 面の目録の位置: TTC なら見出しの表の位置、TrueType なら 0 だけ。
///
/// # 契約
/// - 拒む: TTC の見出しを読めなければ `None`
/// - 後: TTC は numFonts の目録の位置、他は `[0]` @test(the_collection_faces_are_named_in_every_language)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Vec<usize>>)]
fn directories(bytes: &[u8]) -> Option<Vec<usize>> {
    let r = Reader { bytes };
    if r.u32(0)? != TTC_TAG {
        return Some(vec![0]);
    }
    let count = usize::try_from(r.u32(8)?).ok()?;
    let mut dirs = Vec::new();
    for index in 0..count {
        let at = index.checked_mul(4)?.checked_add(12)?;
        dirs.push(usize::try_from(r.u32(at)?).ok()?);
    }
    Some(dirs)
}

/// 名前表の (3, 1) の番号 1 から 4 の綴り。
///
/// # 契約
/// - 拒む: レコードか綴りを読めなければ `None`
/// - 後: 名前表の順の (言語・番号・綴り) @test(the_collection_faces_are_named_in_every_language)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(Reader) -> Option<Vec<Spelling>>)]
fn spellings(name: Reader<'_>) -> Option<Vec<Spelling>> {
    let count = usize::from(name.u16(2)?);
    let storage = usize::from(name.u16(4)?);
    let mut found = Vec::new();
    for index in 0..count {
        let at = index.checked_mul(12)?.checked_add(6)?;
        let (platform, encoding, id) = (name.u16(at)?, name.u16(at.checked_add(2)?)?, name.u16(at.checked_add(6)?)?);
        if (platform, encoding) != (3, 1) || !matches!(id, 1..=4) {
            continue;
        }
        let language = name.u16(at.checked_add(4)?)?;
        let length = usize::from(name.u16(at.checked_add(8)?)?);
        let base = storage.checked_add(usize::from(name.u16(at.checked_add(10)?)?))?;
        let mut units = Vec::new();
        for k in 0..length.checked_div(2)? {
            units.push(name.u16(base.checked_add(k.checked_mul(2)?)?)?);
        }
        found.push(Spelling { language, id, units });
    }
    Some(found)
}

/// 名前表の名前 1 の (3, 1) の綴り: 全ての言語と英語 (0x409)。
///
/// # 契約
/// - 拒む: レコードか綴りを読めなければ `None`
/// - 後: (全ての言語の綴りを名前表の順に重なりを除いて, 最後の英語の綴り) @test(the_collection_faces_are_named_in_every_language)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(Reader) -> Option<(Vec<Vec<u16>>, Vec<u16>)>)]
pub(super) fn family_names(name: Reader<'_>) -> Option<(Vec<Vec<u16>>, Vec<u16>)> {
    let mut names: Vec<Vec<u16>> = Vec::new();
    let mut english = Vec::new();
    for Spelling { language, id, units } in spellings(name)? {
        if id != 1 {
            continue;
        }
        if language == 0x409 {
            english.clone_from(&units);
        }
        if !names.contains(&units) {
            names.push(units);
        }
    }
    Some((names, english))
}

/// GetOutlineTextMetricsA の寸法の欄を、OS/2・head・hhea・post の表から読む。
///
/// # 契約
/// - 拒む: 欄が表に収まらなければ `None`
/// - 後: 表の値のまま @test(the_pgothic_outline_units_are_read)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(Reader, Reader, Reader, Reader) -> Option<OutlineUnits>)]
fn outline_units(os2: Reader<'_>, head: Reader<'_>, hhea: Reader<'_>, post: Reader<'_>) -> Option<OutlineUnits> {
    Some(OutlineUnits {
        panose: *os2.bytes.get(32..42)?.first_chunk::<10>()?,
        embedding: os2.u16(8)?,
        selection: os2.u16(62)?,
        slope: [hhea.i16(18)?, hhea.i16(20)?],
        italic_angle: post.u32(4)?,
        typo: [os2.i16(68)?, os2.i16(70)?, os2.i16(72)?],
        bounds: [head.i16(36)?, head.i16(38)?, head.i16(40)?, head.i16(42)?],
        mac: [hhea.i16(4)?, hhea.i16(6)?, hhea.i16(8)?],
        lowest_ppem: head.u16(46)?,
        subscript: [os2.i16(10)?, os2.i16(12)?, os2.i16(14)?, os2.i16(16)?],
        superscript: [os2.i16(18)?, os2.i16(20)?, os2.i16(22)?, os2.i16(24)?],
        strikeout: [os2.i16(26)?, os2.i16(28)?],
        underline: [post.i16(8)?, post.i16(10)?],
    })
}

/// hmtx の送り幅の並び (hhea の numberOfHMetrics の数)。
///
/// # 契約
/// - 拒む: numberOfHMetrics が 0 か、hmtx に収まらなければ `None`
/// - 後: hmtx の頭から numberOfHMetrics の advanceWidth @test(the_pgothic_advances_follow_hmtx)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(Reader, Reader) -> Option<Vec<u16>>)]
fn advances(hhea: Reader<'_>, hmtx: Reader<'_>) -> Option<Vec<u16>> {
    let count = usize::from(hhea.u16(34)?);
    if count == 0 {
        return None;
    }
    (0..count).map(|index| hmtx.u16(index.checked_mul(4)?)).collect()
}

impl FontFile {
    /// ファイルの中身から面を読む。
    ///
    /// # 契約
    /// - 拒む: 目録・名前表・cmap・head・OS/2・post・hhea・hmtx を読めない面があれば `None`
    /// - 後: 目録の順の面 (名前・文字の対応・寸法の欄・送り幅) @test(the_collection_faces_are_named_in_every_language)
    ///
    /// 篩型で絞らない: 中身はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&[u8]) -> Option<FontFile>)]
    pub fn parse(bytes: &[u8]) -> Option<FontFile> {
        let mut faces = Vec::new();
        for dir in directories(bytes)? {
            let tables = tables_at(bytes, dir)?;
            let (names, english) = family_names(tables.get(*b"name")?)?;
            let cmap = character_map(tables.get(*b"cmap")?)?;
            let upm = tables.get(*b"head")?.u16(18)?;
            let os2 = tables.get(*b"OS/2")?;
            let win_line = u32::from(os2.u16(74)?).checked_add(u32::from(os2.u16(76)?))?;
            let head = tables.get(*b"head")?;
            let box_width = i32::from(head.i16(40)?).checked_sub(i32::from(head.i16(36)?))?;
            let panose = Panose { family: *os2.bytes.get(32)?, serif: *os2.bytes.get(33)? };
            let fixed_pitch = tables.get(*b"post")?.u32(12)? != 0;
            let advances = advances(tables.get(*b"hhea")?, tables.get(*b"hmtx")?)?;
            let outline = outline_units(os2, tables.get(*b"head")?, tables.get(*b"hhea")?, tables.get(*b"post")?)?;
            let spellings = spellings(tables.get(*b"name")?)?;
            let (win_ascent, average_width, weight, char_range) = (os2.u16(74)?, os2.i16(2)?, os2.u16(4)?, CharRange { first: os2.u16(64)?, last: os2.u16(66)? });
            faces.push(Face { names, english, cmap, upm, win_line, win_ascent, average_width, box_width, weight, panose, fixed_pitch, char_range, advances, outline, spellings });
        }
        Some(FontFile { faces, bytes: bytes.into() })
    }
}

#[cfg(test)]
mod tests;
