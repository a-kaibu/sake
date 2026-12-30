//! 機械のフォントのファイル (C:\Windows\Fonts の TrueType と TrueType の集まり) の面の読み出し。
//!
//! 一つのファイルは TrueType (目録が頭) か TrueType の集まり (`ttcf`、面ごとの目録の位置の表) で、
//! 面ごとに名前 1 (ファミリ) の全ての言語の綴り・文字の対応 (cmap)・寸法の欄 (head・OS/2・post)・送り幅 (hhea と hmtx)
//! を読む。OpenType の仕様 (Microsoft Learn の TTC の見出し・head・OS/2・post・hhea・hmtx) に従う。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::{cleartype::{Dropout, Point}, design::long_metric, strike::Strikes};
use super::ttf::{OutlinePoint, Reader, Tables, character_map, composite, glyph_offset, instructions, outline, tables_at};
use std::ops::RangeInclusive;
use std::rc::Rc;

mod device;
mod kerning;
mod saved;
pub use kerning::{Kerning, kerning_at};
mod drawn;
mod names;
use names::directories;
pub use names::{spellings, Families, family_names};
mod scan;
pub use scan::ScanControl;
mod measures;
use measures::{outline_units, char_range, advances, shared_strikes, behaviors, strikes};
mod measured;
pub use measured::{Panose, CharRange, OutlineUnits, Spelling};

/// 一つの面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    /// 名前 1 (ファミリ) の (3, 1) の全ての言語の綴り (名前表の順、重なりは一つ)。
    pub names: Vec<Vec<u16>>,
    /// 英語 (0x409) の名前 1。無ければ空。
    pub english: Vec<u16>,
    /// 日本語 (0x411) の名前 1。無ければ英語と同じ。
    pub japanese: Vec<u16>,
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
    /// 文字の範囲 ([`char_range`])。
    pub char_range: CharRange,
    /// hhea の minLeftSideBearing。
    pub left_bearing: i16,
    /// グリフの送り幅 (hmtx の advanceWidth、hhea の numberOfHMetrics の数。後ろのグリフは最後の値)。
    pub advances: Vec<u16>,
    /// グリフの数 (maxp の numGlyphs)。
    pub glyph_count: u16,
    /// 埋め込みビットマップの表 ([`FontFile::strikes`]) の添字。無い面は `None`。
    pub bitmaps: Option<usize>,
    /// GetOutlineTextMetricsA の寸法の欄。
    pub outline: OutlineUnits,
    /// 名前表の (3, 1) の番号 1 から 4 の綴り。
    pub spellings: Vec<Spelling>,
    /// 目録の位置 (ファイルの頭から)。
    pub directory: usize,
    /// グリフの位置の表 (loca) が 4 バイトの形 (head の indexToLocFormat が 1) か。
    pub long_offsets: bool,
    /// 大きさごとの描き方 (gasp の (rangeMaxPPEM, rangeGaspBehavior)、表の順)。無ければ空。
    pub behaviors: Vec<(u16, u16)>,
    /// 埋め込みのビットマップの em の画素の数 (EBLC の ppemY)。無ければ空。
    pub strikes: Vec<u8>,
    /// 送り幅が大きさに比例し始める大きさの表 (LTSH) の、ファイルの頭からの位置。無い面は `None`。
    pub linear: Option<usize>,
    /// 細い所の標本の補い方の決まり (prep の頭)。測った形の prep でなければ `None`。
    pub scan_control: Option<ScanControl>,
}

impl Face {
    /// この面の文字 `code` のグリフの番号 (対応の並びは符号位置の順なので、半分ずつ狭めて探す)。
    ///
    /// # 契約
    /// - 拒む: 文字が面の対応に無ければ `None`
    /// - 後: 対応の並びのその文字のグリフ @test(the_binary_search_finds_what_a_scan_finds)
    #[must_use]
    pub fn glyph_of(&self, code: u32) -> Option<u16> {
        let at = self.cmap.partition_point(|(have, _)| *have < code);
        match self.cmap.get(at) {
            Some((have, glyph)) if *have == code => Some(*glyph),
            Some(_) | None => None,
        }
    }

    /// 行の高さ (usWinAscent + usWinDescent) が em の単位と同じか (正の lfHeight の大きさが em の画素の数と同じになる)。
    ///
    /// # 契約
    /// - 後: usWinAscent + usWinDescent = unitsPerEm なら真 @test(the_pgothic_dialog_font_has_measured_base_units)
    #[must_use]
    pub fn line_is_em(&self) -> bool {
        self.win_line == u32::from(self.upm)
    }

    /// em が `ppem` 画素の大きさの輪郭の、細い所の標本の補い方。
    ///
    /// # 契約
    /// - 拒む: prep が測った形でないか、輪郭の先端も補う大きさ (測っていない) なら `None`
    /// - 後: prep の補う上限までは先端を除いて補い、超えれば補わない @test(the_scan_control_comes_from_the_prep_program)
    #[must_use]
    pub fn dropout(&self, ppem: u32) -> Option<Dropout> {
        let control = self.scan_control?;
        if ppem > u32::from(control.filled) {
            Some(Dropout::Off)
        } else if ppem > u32::from(control.stubs) {
            Some(Dropout::WithoutStubs)
        } else {
            None
        }
    }

    /// em が `ppem` 画素の大きさを、グリフの命令も埋め込みのビットマップも使わない輪郭で描くか。
    ///
    /// # 契約
    /// - 後: gasp で最初に届く範囲が [`SMOOTH_OUTLINE`] で、EBLC にその大きさが無ければ真 @test(the_small_sizes_use_bitmaps_and_instructions)
    #[must_use]
    pub fn draws_plain_outlines(&self, ppem: u32) -> bool {
        self.behavior(ppem) == Some(SMOOTH_OUTLINE) && !self.has_strike(ppem)
    }

    /// gasp がその大きさに決める描き方。
    ///
    /// # 契約
    /// - 拒む: 範囲が届かなければ `None`
    /// - 後: 最初に届く範囲の rangeGaspBehavior @test(the_small_sizes_use_bitmaps_and_instructions)
    #[must_use]
    pub fn behavior(&self, ppem: u32) -> Option<u16> {
        self.behaviors.iter().find(|(most, _)| u32::from(*most) >= ppem).map(|(_, behavior)| *behavior)
    }

    /// em が `ppem` 画素の大きさで、gasp が灰色のなめらかさ (GASP_DOGRAY) を許すか。
    ///
    /// # 契約
    /// - 拒む: gasp の範囲が届かなければ `None`
    /// - 後: 届いた範囲の GASP_DOGRAY @test(the_small_sizes_use_bitmaps_and_instructions)
    #[must_use]
    pub fn grays(&self, ppem: u32) -> Option<bool> {
        self.behavior(ppem).map(|behavior| behavior & GASP_DOGRAY != 0)
    }

    /// em が `ppem` 画素の大きさの埋め込みのビットマップがあるか。
    ///
    /// # 契約
    /// - 後: EBLC にその大きさがあれば真 @test(the_small_sizes_use_bitmaps_and_instructions)
    #[must_use]
    pub fn has_strike(&self, ppem: u32) -> bool {
        self.strikes.iter().any(|strike| u32::from(*strike) == ppem)
    }
}

/// gasp の GASP_GRIDFIT・GASP_DOGRAY・GASP_SYMMETRIC_SMOOTHING で GASP_SYMMETRIC_GRIDFIT の無い値: ClearType は格子に合わせず縦も平滑化する。
const SMOOTH_OUTLINE: u16 = 0x000B;

/// gasp の GASP_DOGRAY。
const GASP_DOGRAY: u16 = 2;

/// 命令を実行したグリフ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hinted {
    /// 輪郭ごとの点 (1/64 画素、y は上向き)。
    pub contours: Vec<Vec<Point>>,
    /// 細い所の標本の補い方。
    pub dropout: Dropout,
    /// 命令の決めた送り幅の画素の数。
    pub advance: i32,
}

/// グリフの、命令を実行する前の輪郭。
struct Written<'a> {
    /// 輪郭の箱の左の端 (em の単位)。
    left: i16,
    /// 輪郭ごとの点 (制御点も)。
    contours: Vec<Vec<OutlinePoint>>,
    /// 命令のバイト。
    code: &'a [u8],
}

/// 一つのフォントのファイル: 中身と面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFile {
    /// 機械のフォントなら、ファイルの名前。ゲストが渡した中身なら無い。
    pub machine: Option<String>,
    /// 面 (TTC の目録の順)。
    pub faces: Vec<Face>,
    /// 埋め込みビットマップの表 (同じ表を指す面は一つを分け合う)。
    pub strikes: Vec<Strikes>,
    /// 中身 (グリフの輪郭は使うときに読む)。
    pub bytes: Rc<[u8]>,
}

/// 実行に添えた機械のフォント。状態ではないので、保存には入れず、読む側が渡す ([`sake_save::read_with`])。
#[derive(Debug, Default)]
pub struct MachineFonts(pub Vec<FontFile>);

/// 横に書く字の形も幅も、頼まれなければ替えない特徴 (GSUB・GPOS の FeatureTag)。
const SETTLED: [u32; 4] = [u32::from_be_bytes(*b"ccmp"), u32::from_be_bytes(*b"jp90"), u32::from_be_bytes(*b"vert"), u32::from_be_bytes(*b"mark")];

/// GSUB か GPOS の表 `table` の特徴が、全て [`SETTLED`] か。
///
/// # 契約
/// - 後: 他の特徴があるか、特徴の並びを読めなければ偽 @test(the_gothic_faces_do_not_reshape)
fn settled(table: &Reader<'_>) -> bool {
    let Some(list) = table.u16(6).map(usize::from) else { return false };
    let Some(count) = table.u16(list).map(usize::from) else { return false };
    (0..count).all(|index| table.u32(list.saturating_add(2).saturating_add(index.saturating_mul(6))).is_some_and(|tag| SETTLED.contains(&tag)))
}

impl FontFile {
    /// ファイルの中身から面を読む。
    ///
    /// # 契約
    /// - 拒む: 目録・名前表・cmap・head・OS/2・post・hhea・hmtx を読めない面があれば `None`
    /// - 後: 目録の順の面 (名前・文字の対応・寸法の欄・送り幅・埋め込みビットマップ) @test(the_collection_faces_are_named_in_every_language)
    pub fn parse(bytes: &[u8]) -> Option<FontFile> {
        let mut faces = Vec::new();
        let mut bitmaps = Vec::new();
        for dir in directories(bytes)? {
            let tables = tables_at(bytes, dir)?;
            let Families { every: names, english, japanese } = family_names(tables.get(*b"name")?)?;
            let cmap = character_map(tables.get(*b"cmap")?)?;
            let upm = tables.get(*b"head")?.u16(18)?;
            let os2 = tables.get(*b"OS/2")?;
            let win_line = u32::from(os2.u16(74)?).checked_add(u32::from(os2.u16(76)?))?;
            let head = tables.get(*b"head")?;
            let box_width = i32::from(head.i16(40)?).checked_sub(i32::from(head.i16(36)?))?;
            let panose = Panose { family: *os2.bytes.get(32)?, serif: *os2.bytes.get(33)?, proportion: *os2.bytes.get(35)? };
            let fixed_pitch = tables.get(*b"post")?.u32(12)? != 0;
            let advances = advances(tables.get(*b"hhea")?, tables.get(*b"hmtx")?)?;
            let outline = outline_units(os2, tables.get(*b"head")?, tables.get(*b"hhea")?, tables.get(*b"post")?)?;
            let spellings = spellings(tables.get(*b"name")?, 1..=4)?;
            let (win_ascent, average_width, weight, char_range) = (os2.u16(74)?, os2.i16(2)?, os2.u16(4)?, char_range(CharRange { first: os2.u16(64)?, last: os2.u16(66)? }, &cmap));
            let behaviors = tables.get(*b"gasp").map(behaviors).absent(Absent::NotFound, Some(Vec::new()))?;
            let strikes = tables.get(*b"EBLC").map(strikes).absent(Absent::NotFound, Some(Vec::new()))?;
            let linear = tables.position(*b"LTSH");
            let scan_control = tables.get(*b"prep").and_then(|prep| ScanControl::read(prep.bytes));
            let long_offsets = head.i16(50)? == 1;
            let left_bearing = tables.get(*b"hhea")?.i16(12)?;
            let glyph_count = tables.get(*b"maxp")?.u16(4)?;
            faces.push(Face { names, left_bearing, english, japanese, cmap, upm, win_line, win_ascent, average_width, box_width, weight, panose, fixed_pitch, char_range, advances, glyph_count, outline, spellings, directory: dir, long_offsets, behaviors, strikes, linear, scan_control, bitmaps: shared_strikes(&tables, &mut bitmaps) });
        }
        Some(FontFile { machine: None, faces, strikes: bitmaps, bytes: bytes.into() })
    }
}

pub mod hinted;

#[cfg(test)]
pub mod tests;
