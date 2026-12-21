//! 機械のフォントのファイル (C:\Windows\Fonts の TrueType と TrueType の集まり) の面の読み出し。
//!
//! 一つのファイルは TrueType (目録が頭) か TrueType の集まり (`ttcf`、面ごとの目録の位置の表) で、
//! 面ごとに名前 1 (ファミリ) の全ての言語の綴り・文字の対応 (cmap)・寸法の欄 (head・OS/2・post)・送り幅 (hhea と hmtx)
//! を読む。OpenType の仕様 (Microsoft Learn の TTC の見出し・head・OS/2・post・hhea・hmtx) に従う。

use super::strike::Strikes;
use super::ttf::{Reader, Tables, character_map, tables_at};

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
    /// 埋め込みビットマップの表 ([`FontFile::strikes`]) の添字。無い面は `None`。
    pub strikes: Option<usize>,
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
    /// 埋め込みビットマップの表 (同じ表を指す面は一つを分け合う)。
    pub strikes: Vec<Strikes>,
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

/// 名前表の名前 1 の (3, 1) の綴り: 全ての言語と英語 (0x409)。
///
/// # 契約
/// - 拒む: レコードか綴りを読めなければ `None`
/// - 後: (全ての言語の綴りを名前表の順に重なりを除いて, 最後の英語の綴り) @test(the_collection_faces_are_named_in_every_language)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(Reader) -> Option<(Vec<Vec<u16>>, Vec<u16>)>)]
pub(super) fn family_names(name: Reader<'_>) -> Option<(Vec<Vec<u16>>, Vec<u16>)> {
    let count = usize::from(name.u16(2)?);
    let storage = usize::from(name.u16(4)?);
    let mut names: Vec<Vec<u16>> = Vec::new();
    let mut english = Vec::new();
    for index in 0..count {
        let at = index.checked_mul(12)?.checked_add(6)?;
        let key = (name.u16(at)?, name.u16(at.checked_add(2)?)?, name.u16(at.checked_add(6)?)?);
        if key != (3, 1, 1) {
            continue;
        }
        let language = name.u16(at.checked_add(4)?)?;
        let length = usize::from(name.u16(at.checked_add(8)?)?);
        let base = storage.checked_add(usize::from(name.u16(at.checked_add(10)?)?))?;
        let mut units = Vec::new();
        for k in 0..length.checked_div(2)? {
            units.push(name.u16(base.checked_add(k.checked_mul(2)?)?)?);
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

/// 面の埋め込みビットマップの表の添字。前の面と同じ表なら分け合い、初めての表なら `strikes` に足す。
///
/// # 契約
/// - 拒む: EBLC か EBDT が無ければ `None`
/// - 後: 中身の同じ表の添字。無ければ写しを終わりに足した添字 @test(the_faces_share_one_copy_of_the_strikes)
/// - 変える: strikes
///
/// 篩型で絞らない: 表はどの長さでも (比べて写すだけ)
#[flux_rs::spec(fn(&Tables, &mut Vec<Strikes>) -> Option<usize>)]
fn shared_strikes(tables: &Tables<'_>, strikes: &mut Vec<Strikes>) -> Option<usize> {
    let places = tables.get(*b"EBLC")?.bytes;
    let images = tables.get(*b"EBDT")?.bytes;
    for (index, known) in strikes.iter().enumerate() {
        if known.places == places && known.images == images {
            return Some(index);
        }
    }
    strikes.push(Strikes { places: places.to_vec(), images: images.to_vec() });
    strikes.len().checked_sub(1)
}

impl FontFile {
    /// ファイルの中身から面を読む。
    ///
    /// # 契約
    /// - 拒む: 目録・名前表・cmap・head・OS/2・post・hhea・hmtx を読めない面があれば `None`
    /// - 後: 目録の順の面 (名前・文字の対応・寸法の欄・送り幅・埋め込みビットマップ) @test(the_collection_faces_are_named_in_every_language)
    ///
    /// 篩型で絞らない: 中身はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&[u8]) -> Option<FontFile>)]
    pub fn parse(bytes: &[u8]) -> Option<FontFile> {
        let mut faces = Vec::new();
        let mut strikes = Vec::new();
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
            let (win_ascent, average_width, weight, char_range) = (os2.u16(74)?, os2.i16(2)?, os2.u16(4)?, CharRange { first: os2.u16(64)?, last: os2.u16(66)? });
            faces.push(Face { names, english, cmap, upm, win_line, win_ascent, average_width, box_width, weight, panose, fixed_pitch, char_range, advances, strikes: shared_strikes(&tables, &mut strikes) });
        }
        Some(FontFile { faces, strikes })
    }
}

#[cfg(test)]
mod tests;
