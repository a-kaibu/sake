//! 機械のフォントのファイル (C:\Windows\Fonts の TrueType と TrueType の集まり) の面の読み出し。
//!
//! 一つのファイルは TrueType (目録が頭) か TrueType の集まり (`ttcf`、面ごとの目録の位置の表) で、
//! 面ごとに名前 1 (ファミリ) の全ての言語の綴り・文字の対応 (cmap)・寸法の欄 (head・OS/2・post)・送り幅 (hhea と hmtx)
//! を読む。OpenType の仕様 (Microsoft Learn の TTC の見出し・head・OS/2・post・hhea・hmtx) に従う。

use sake_num::{Absent, OrAbsent as _};
use sake_save::{Input, LoadError, Save, Writer, variant};
use sake_save::shape::{Shape, Shapes};
use super::bytecode::{Compatible, Machine, Ppem, Program, Raster, Set};
use super::cleartype::{Dropout, Point};
use super::design::long_metric;
use super::strike::{StrikeError, Strikes};
use super::ttf::{OutlinePoint, Reader, Tables, character_map, composite, glyph_offset, instructions, outline, tables_at};
use std::ops::RangeInclusive;
use std::rc::Rc;

/// OS/2 の PANOSE のうち、使う三つ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Panose {
    /// bFamilyType。
    #[save(1)]
    pub family: u8,
    /// bSerifStyle。
    #[save(2)]
    pub serif: u8,
    /// bProportion。
    #[save(3)]
    pub proportion: u8,
}

/// OS/2 の文字の範囲。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct CharRange {
    /// usFirstCharIndex。
    #[save(1)]
    pub first: u16,
    /// usLastCharIndex。
    #[save(2)]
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

/// 大きさごとの標本の補い方の決まり: prep の頭の命令が SCANCTRL と SCANTYPE に渡す値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanControl {
    /// 補う大きさの上限 (em の画素の数)。
    filled: u16,
    /// そのうち、輪郭の先端も補う (SCANTYPE 0) 大きさの上限。
    stubs: u16,
}

impl ScanControl {
    /// prep の頭から読む。MS ゴシックの三つの面の prep は次の命令で始まる (OpenType の仕様の命令の番号)。
    ///
    /// ```text
    /// SVTCA[0]
    /// MPPEM <= filled なら { MPPEM <= stubs なら { SCANCTRL 0x1FF, SCANTYPE 0 } 他は { SCANCTRL 0x1FF, SCANTYPE 1 } }
    /// 他は { SCANCTRL 0 }
    /// ```
    ///
    /// # 契約
    /// - 拒む: 頭の命令がこの形でなければ `None`
    /// - 後: 二つの上限 @test(the_scan_control_comes_from_the_prep_program)
    fn read(prep: &[u8]) -> Option<ScanControl> {
        let head: &[u8; 34] = prep.first_chunk()?;
        let limit = |at: usize| Some(u16::from_be_bytes([*head.get(at)?, *head.get(at.checked_add(1)?)?]));
        let found = ScanControl { filled: limit(3)?, stubs: limit(9)? };
        (*head == found.program()).then_some(found)
    }

    /// この上限を持つ prep の頭の命令。
    ///
    /// # 契約
    /// - 後: [`ScanControl::read`] の読む形の 34 バイト @test(the_scan_control_comes_from_the_prep_program)
    #[rustfmt::skip]
    const fn program(self) -> [u8; 34] {
        const SVTCA: u8 = 0x00;
        const MPPEM: u8 = 0x4B;
        const PUSHB: u8 = 0xB0;
        const PUSHW: u8 = 0xB8;
        const LTEQ: u8 = 0x51;
        const IF: u8 = 0x58;
        const ELSE: u8 = 0x1B;
        const EIF: u8 = 0x59;
        const SCANCTRL: u8 = 0x85;
        const SCANTYPE: u8 = 0x8D;
        let ([f1, f0], [s1, s0]) = (self.filled.to_be_bytes(), self.stubs.to_be_bytes());
        [
            SVTCA,
            MPPEM, PUSHW, f1, f0, LTEQ, IF,
                MPPEM, PUSHW, s1, s0, LTEQ, IF,
                    PUSHW, 0x01, 0xFF, SCANCTRL, PUSHB, 0, SCANTYPE,
                ELSE,
                    PUSHW, 0x01, 0xFF, SCANCTRL, PUSHB, 1, SCANTYPE,
                EIF,
            ELSE,
                PUSHB, 0, SCANCTRL,
            EIF,
        ]
    }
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

/// gasp の範囲の並び。
///
/// # 契約
/// - 拒む: 範囲の数の分だけ読めなければ `None`
/// - 後: (rangeMaxPPEM, rangeGaspBehavior) の表の順 @test(the_small_sizes_use_bitmaps_and_instructions)
fn behaviors(gasp: Reader<'_>) -> Option<Vec<(u16, u16)>> {
    let range = |index: usize| {
        let at = index.checked_mul(4)?.checked_add(4)?;
        Some((gasp.u16(at)?, gasp.u16(at.checked_add(2)?)?))
    };
    (0..usize::from(gasp.u16(2)?)).map(range).collect()
}

/// EBLC の埋め込みのビットマップの大きさ (ppemY) の並び。
///
/// # 契約
/// - 拒む: numSizes の分だけ読めなければ `None`
/// - 後: BitmapSize の ppemY の表の順 @test(the_small_sizes_use_bitmaps_and_instructions)
fn strikes(eblc: Reader<'_>) -> Option<Vec<u8>> {
    let count = usize::try_from(eblc.u32(4)?).ok()?;
    (0..count).map(|index| eblc.bytes.get(index.checked_mul(48)?.checked_add(53)?).copied()).collect()
}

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

/// 機械のフォントは名前で、ゲストが渡したものは中身で書く。面は中身から読み直す。
impl Save for FontFile {
    fn save(&self, out: &mut Writer) {
        match &self.machine {
            Some(name) => out.variant(1, |out| name.save(out)),
            None => out.variant(2, |out| self.bytes.save(out)),
        }
    }

    fn load(input: Input<'_>) -> Result<FontFile, LoadError> {
        match variant(input)? {
            (1, input) => {
                let name = String::load(input)?;
                let MachineFonts(fonts) = input.tables()?;
                fonts.iter().find(|font| font.machine.as_ref() == Some(&name)).cloned().ok_or(LoadError::Unlinked)
            }
            (2, input) => FontFile::parse(input.bytes()).ok_or(LoadError::Malformed),
            _ => Err(LoadError::Newer),
        }
    }

    fn shape(shapes: &Shapes) -> Shape {
        Shape::kinds([(1, String::shape(shapes)), (2, <Rc<[u8]>>::shape(shapes))])
    }
}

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

/// TTC の見出しの印。
const TTC_TAG: u32 = u32::from_be_bytes(*b"ttcf");

/// 面の目録の位置: TTC なら見出しの表の位置、TrueType なら 0 だけ。
///
/// # 契約
/// - 拒む: TTC の見出しを読めなければ `None`
/// - 後: TTC は numFonts の目録の位置、他は `[0]` @test(the_collection_faces_are_named_in_every_language)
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

/// 名前表の (3, 1) の、番号が `wanted` の範囲の綴り。
///
/// # 契約
/// - 拒む: レコードか綴りを読めなければ `None`
/// - 後: 名前表の順の、範囲の番号の (言語・番号・綴り) @test(the_collection_faces_are_named_in_every_language)
#[must_use]
pub fn spellings(name: Reader<'_>, wanted: RangeInclusive<u16>) -> Option<Vec<Spelling>> {
    let count = usize::from(name.u16(2)?);
    let storage = usize::from(name.u16(4)?);
    let mut found = Vec::new();
    for index in 0..count {
        let at = index.checked_mul(12)?.checked_add(6)?;
        let (platform, encoding, id) = (name.u16(at)?, name.u16(at.checked_add(2)?)?, name.u16(at.checked_add(6)?)?);
        if (platform, encoding) != (3, 1) || !wanted.contains(&id) {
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

/// 名前表の名前 1 の (3, 1) の綴り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Families {
    /// 全ての言語の綴り (名前表の順、重なりは一つ)。
    pub every: Vec<Vec<u16>>,
    /// 英語 (0x409)。無ければ空。
    pub english: Vec<u16>,
    /// 日本語 (0x411)。無ければ英語と同じ。
    pub japanese: Vec<u16>,
}

/// 名前表の名前 1 の (3, 1) の綴り: 全ての言語と英語 (0x409) と日本語 (0x411)。
///
/// # 契約
/// - 拒む: レコードか綴りを読めなければ `None`
/// - 後: 全ての言語の綴りを名前表の順に重なりを除いたものと、最後の英語と日本語の綴り @test(the_collection_faces_are_named_in_every_language)
#[must_use]
pub fn family_names(name: Reader<'_>) -> Option<Families> {
    let mut every: Vec<Vec<u16>> = Vec::new();
    let mut english = Vec::new();
    let mut japanese = None;
    let read = spellings(name, 1..=1)?;
    for Spelling { language, id: _, units } in read {
        if language == 0x409 {
            english.clone_from(&units);
        }
        if language == 0x411 {
            japanese = Some(units.clone());
        }
        if !every.contains(&units) {
            every.push(units);
        }
    }
    let japanese = japanese.absent_with(Absent::Omitted, || english.clone());
    Some(Families { every, english, japanese })
}

/// GetOutlineTextMetricsA の寸法の欄を、OS/2・head・hhea・post の表から読む。
///
/// # 契約
/// - 拒む: 欄が表に収まらなければ `None`
/// - 後: 表の値のまま @test(the_pgothic_outline_units_are_read)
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

/// 寸法の関数の答える、面の文字の範囲: OS/2 の範囲 `written` と、文字の対応 `cmap` (符号位置の順) から。
///
/// OpenType の仕様の usLastCharIndex は、BMP の外の文字のある面では 0xFFFF。Windows 実機 (guest/meiryow.ja-golden のメイリオ) は、
/// そのとき対応にある BMP の最後の文字 (U+FFEE) を答える。
///
/// # 契約
/// - 後: 最後が 0xFFFF なら対応の 0xFFFF より小さい最後の文字 (無ければ 0xFFFF)、他は `written` のまま @test(the_last_character_comes_from_the_map_beyond_the_plane) @test(sake::guests meiryow_matches_japanese_windows)
fn char_range(written: CharRange, cmap: &[(u32, u16)]) -> CharRange {
    if written.last != u16::MAX {
        return written;
    }
    let below = cmap.partition_point(|(code, _)| *code < u32::from(u16::MAX));
    let last = below.checked_sub(1).and_then(|at| cmap.get(at)).and_then(|(code, _)| u16::try_from(*code).ok());
    CharRange { last: last.absent(Absent::Omitted, written.last), ..written }
}

/// hmtx の送り幅の並び (hhea の numberOfHMetrics の数)。
///
/// # 契約
/// - 拒む: numberOfHMetrics が 0 か、hmtx に収まらなければ `None`
/// - 後: hmtx の頭から numberOfHMetrics の advanceWidth @test(the_pgothic_advances_follow_hmtx)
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

    /// 面 `face` が、字の並びで形か幅を替えるか。
    ///
    /// # 契約
    /// - 後: kern の表があるか、GSUB か GPOS に [`SETTLED`] の他の特徴があるか、表を読めなければ真 @test(the_gothic_faces_do_not_reshape) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    #[must_use]
    pub fn reshapes(&self, face: &Face) -> bool {
        let Some(tables) = tables_at(&self.bytes, face.directory) else { return true };
        let changes = |tag| tables.get(tag).is_some_and(|table| !settled(&table));
        tables.get(*b"kern").is_some() || changes(*b"GSUB") || changes(*b"GPOS")
    }

    /// 面 `face` のグリフ `glyph` の送り幅が大きさに比例し始める em の画素の数 (LTSH の yPels)。
    ///
    /// # 契約
    /// - 拒む: LTSH が無いか、番号のグリフが無ければ `None`
    /// - 後: yPels の値 @test(the_linear_sizes_are_read)
    #[must_use]
    pub fn linear_from(&self, face: &Face, glyph: u16) -> Option<u8> {
        let table = face.linear?;
        if glyph >= (Reader { bytes: &self.bytes }).u16(table.checked_add(2)?)? {
            return None;
        }
        self.bytes.get(table.checked_add(4)?.checked_add(usize::from(glyph))?).copied()
    }

    /// 面 `face` の表 hdmx の、em が `ppem` 画素の大きさのグリフ `glyph` の送り幅 (フォントの作り手が命令で決めた幅を書いた表)。
    ///
    /// # 契約
    /// - 拒む: hdmx が無いか、その大きさの記録が無いか、グリフが記録の外なら `None`
    /// - 後: 記録の送り幅 @test(the_device_widths_are_those_of_windows)
    #[must_use]
    pub fn device_advance(&self, face: &Face, glyph: u16, ppem: u32) -> Option<u8> {
        let table = tables_at(&self.bytes, face.directory)?.position(*b"hdmx")?;
        let reader = Reader { bytes: &self.bytes };
        let records = reader.u16(table.checked_add(2)?)?;
        let size = usize::try_from(reader.u32(table.checked_add(4)?)?).ok()?;
        let record = (0..usize::from(records))
            .filter_map(|index| table.checked_add(8)?.checked_add(index.checked_mul(size)?))
            .find(|&at| self.bytes.get(at).is_some_and(|&have| u32::from(have) == ppem))?;
        let at = usize::from(glyph).checked_add(2).filter(|&at| at < size)?;
        self.bytes.get(record.checked_add(at)?).copied()
    }

    /// 面 `face` の表 VDMX の、縦横比が 1:1 の装置で em が `ppem` 画素の大きさの、基線から上と下の画素の数
    /// (GDI は tmAscent と tmDescent にこの値を使う。Windows 実機 guest/msgbox.golden)。
    ///
    /// # 契約
    /// - 拒む: VDMX が無いか、1:1 の組が無いか、その大きさの記録が無いか、値が負の向きなら `None`
    /// - 後: (yMax, -yMin) @test(the_device_rows_are_those_of_windows)
    #[must_use]
    pub fn device_rows(&self, face: &Face, ppem: u32) -> Option<(u16, u16)> {
        let table = tables_at(&self.bytes, face.directory)?.position(*b"VDMX")?;
        let reader = Reader { bytes: &self.bytes };
        let ratios = usize::from(reader.u16(table.checked_add(4)?)?);
        let ratio = (0..ratios).find(|&index| {
            let at = index.checked_mul(4).and_then(|at| table.checked_add(6)?.checked_add(at));
            // xRatio、yStartRatio、yEndRatio。全て 0 はどの縦横比にも当たる組。
            at.and_then(|at| self.bytes.get(at.checked_add(1)?..at.checked_add(4)?))
                .is_some_and(|ratio| matches!(*ratio, [0, 0, 0]) || matches!(*ratio, [1, start, end] if start <= 1 && end >= 1))
        })?;
        let offset = table.checked_add(6)?.checked_add(ratios.checked_mul(4)?)?.checked_add(ratio.checked_mul(2)?)?;
        let group = table.checked_add(usize::from(reader.u16(offset)?))?;
        let records = usize::from(reader.u16(group)?);
        let record = (0..records)
            .filter_map(|index| group.checked_add(4)?.checked_add(index.checked_mul(6)?))
            .find(|&at| reader.u16(at).is_some_and(|size| u32::from(size) == ppem))?;
        let above = reader.u16(record.checked_add(2)?)?.cast_signed();
        let below = reader.u16(record.checked_add(4)?)?.cast_signed();
        Some((u16::try_from(above).ok()?, u16::try_from(below.checked_neg()?).ok()?))
    }

    /// 面 `face` のグリフ `glyph` の、glyf の表のバイト。
    ///
    /// # 契約
    /// - 拒む: loca か glyf を読めなければ `None`
    /// - 後: 輪郭の無いグリフは長さ 0 @test(the_outlines_keep_their_control_points)
    fn record(&self, face: &Face, glyph: u16) -> Option<&[u8]> {
        let tables = tables_at(&self.bytes, face.directory)?;
        let (loca, glyf) = (tables.get(*b"loca")?, tables.get(*b"glyf")?);
        let index = usize::from(glyph);
        let start = glyph_offset(&loca, index, face.long_offsets)?;
        let end = glyph_offset(&loca, index.checked_add(1)?, face.long_offsets)?;
        glyf.bytes.get(start..end)
    }

    /// 面 `face` のグリフ `glyph` に輪郭があるか。
    ///
    /// # 契約
    /// - 拒む: [`FontFile::record`] の拒むものなら `None`
    /// - 後: 空白の字は偽 @test(sake::guests gdipmeas::the_default_host_matches_windows)
    #[must_use]
    pub fn has_outline(&self, face: &Face, glyph: u16) -> Option<bool> {
        self.record(face, glyph).map(|record| !record.is_empty())
    }

    /// 面 `face` のグリフ `glyph` の字のファイルの中身。
    ///
    /// # 契約
    /// - 拒む: loca か glyf を読めないか、複合のグリフなら `None`
    /// - 後: 箱の左の端と、輪郭ごとの点と命令のバイト。長さ 0 のグリフは左の端が 0 で、輪郭も命令もなし @test(the_outlines_keep_their_control_points)
    fn program(&self, face: &Face, glyph: u16) -> Option<Written<'_>> {
        let bytes = self.record(face, glyph)?;
        if bytes.is_empty() {
            return Some(Written { left: 0, contours: Vec::new(), code: &[] });
        }
        let ((left, ..), contours) = outline(bytes)?;
        Some(Written { left, contours, code: instructions(bytes)? })
    }

    /// 面 `face` のグリフ `glyph` の送り幅の両端の横の座標 (em の単位)。`left` は輪郭の箱の左の端。
    ///
    /// # 契約
    /// - 拒む: hmtx に無いグリフなら `None`
    /// - 後: 左の端から hmtx の左の余白だけ左と、そこから送り幅だけ右 @test(the_advance_starts_at_the_left_bearing)
    fn sides(&self, face: &Face, glyph: u16, left: i16) -> Option<[i64; 2]> {
        let metrics = tables_at(&self.bytes, face.directory)?.get(*b"hmtx")?;
        let (advance, bearing) = long_metric(metrics, crate::design::Metric { whole: face.advances.len(), index: usize::from(glyph) })?;
        let start = i64::from(left).checked_sub(i64::from(bearing))?;
        Some([start, start.checked_add(i64::from(advance))?])
    }

    /// 面 `face` のグリフ `glyph` の輪郭 (制御点も)。
    ///
    /// # 契約
    /// - 拒む: [`FontFile::program`] の拒むものなら `None`
    /// - 後: 輪郭ごとの点。長さ 0 のグリフは輪郭なし @test(the_outlines_keep_their_control_points)
    #[must_use]
    pub fn contours(&self, face: &Face, glyph: u16) -> Option<Vec<Vec<OutlinePoint>>> {
        self.program(face, glyph).map(|written| written.contours)
    }

    /// 面 `face` に、グリフの命令の前に実行する命令があるか。
    ///
    /// # 契約
    /// - 拒む: 目録を読めなければ `None`
    /// - 後: fpgm か prep の表があれば真 @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[must_use]
    pub fn is_instructed(&self, face: &Face) -> Option<bool> {
        let tables = tables_at(&self.bytes, face.directory)?;
        Some(tables.get(*b"fpgm").is_some() || tables.get(*b"prep").is_some())
    }

    /// 面 `face` のグリフ `glyph` が、送り幅を動かせる命令を持たないか。複合のグリフは全体と全ての部品を調べる。
    ///
    /// # 契約
    /// - 拒む: glyf の表が無い (CFF) か、グリフか部品を読めないか、部品の入れ子が 8 段を越えれば `None`
    /// - 後: 長さ 0 のグリフは真。他は命令のバイトが一つも無いとき真 @test(glyphs_without_instructions_are_plain)
    #[must_use]
    pub fn is_plain_glyph(&self, face: &Face, glyph: u16) -> Option<bool> {
        self.plain_below(face, glyph, 0)
    }

    /// [`FontFile::is_plain_glyph`] の、`depth` 段目の部品。
    fn plain_below(&self, face: &Face, glyph: u16, depth: usize) -> Option<bool> {
        let bytes = self.record(face, glyph)?;
        if bytes.is_empty() {
            return Some(true);
        }
        if bytes.first().is_none_or(|first| *first < 0x80) {
            return instructions(bytes).map(<[u8]>::is_empty);
        }
        (depth < 8).then_some(())?;
        let composite = composite(bytes)?;
        let mut plain = composite.code.is_empty();
        for part in &composite.parts {
            plain = plain && self.plain_below(face, part.glyph, depth.checked_add(1)?)?;
        }
        Some(plain)
    }

    /// 面 `face` の prep が、em が `ppem` 画素の大きさのグリフの命令を止めるか。
    ///
    /// # 契約
    /// - 拒む: 目録か表を読めないか、fpgm と prep を実行できなければ `None`
    /// - 後: INSTCTRL がグリフの命令を止めれば真 @test(the_fonts_of_windows_turn_their_programs_off_below_9_pixels)
    #[must_use]
    pub fn inhibits_instructions(&self, face: &Face, ppem: u16) -> Option<bool> {
        let size = Ppem { wide: u32::from(ppem), tall: u32::from(ppem) };
        Some(self.machine(face, size, Set::Whole, Raster::Bilevel)?.inhibits_glyph_programs())
    }

    /// 面 `face` のグリフ `glyph` の、em が `size` 画素の大きさの命令を実行した輪郭と、細い所の標本の補い方。
    ///
    /// # 契約
    /// - 拒む: 目録を読めないか、[`FontFile::program`] か [`FontFile::sides`] の拒むグリフか、[`Machine`] の拒む命令なら `None`
    /// - 後: 輪郭ごとの点と、命令の決めた送り幅。長さ 0 のグリフは輪郭なし @test(the_hinted_outline_is_that_of_freetype) @test(sake::guests kanawidth_matches_japanese_windows)
    #[must_use]
    pub fn hinted(&self, face: &Face, glyph: u16, size: Ppem) -> Option<Hinted> {
        let Written { left, contours, code } = self.program(face, glyph)?;
        let sides = self.sides(face, glyph, left)?;
        let mut machine = self.machine(face, size, Set::Drawn, Raster::Bilevel)?;
        let contours = machine.fit(&contours, sides, code)?;
        Some(Hinted { contours, dropout: machine.dropout()?, advance: machine.advance()? })
    }

    /// 面 `face` のグリフ `glyph` の、em が `size` 画素の大きさの ClearType の描画の命令を実行した輪郭と、細い所の標本の補い方。
    /// 送り幅は白黒の描画の幅 ([`FontFile::instructed_advance`]) で、輪郭は送り幅の始まりを横の 0 に置く。
    ///
    /// # 契約
    /// - 拒む: [`FontFile::hinted`] と [`FontFile::instructed_advance`] の拒むものなら `None`
    /// - 後: ClearType の実行の輪郭と、白黒の描画の送り幅 @test(sake::guests shellglyphs::the_default_host_matches_windows)
    #[must_use]
    pub fn cleartype_hinted(&self, face: &Face, glyph: u16, size: Ppem) -> Option<Hinted> {
        let record = self.record(face, glyph)?;
        let left = if record.starts_with(&[0xFF, 0xFF]) { composite(record)?.left } else { self.program(face, glyph)?.left };
        let [start, end] = self.sides(face, glyph, left)?;
        let advance = self.instructed_advance(face, glyph, size)?;
        let linear = Compatible::linear(end.checked_sub(start)?, size, face.upm)?;
        let mut machine = self.machine(face, size, Set::Whole, Raster::ClearType(Compatible::of(linear, advance)?))?;
        let mut contours = self.fitted_glyph(face, &mut machine, glyph, 0)?;
        let [origin, _] = machine.ends_of_advance()?;
        for point in contours.iter_mut().flatten() {
            point.x = point.x.checked_sub(origin)?;
        }
        Some(Hinted { contours, dropout: machine.dropout()?, advance: i32::from(advance) })
    }

    /// 面 `face` の、命令の集まり `set` を実行する em が `size` 画素の大きさの機械。
    fn machine(&self, face: &Face, size: Ppem, set: Set, raster: Raster) -> Option<Machine<'_>> {
        let tables = tables_at(&self.bytes, face.directory)?;
        // 命令と CVT の表は無くてもよく、無ければ空と同じ (OpenType の仕様の Optional Tables)。
        let part = |tag| tables.get(tag).map(|table| table.bytes).absent(Absent::NotFound, &[][..]);
        let (functions, prepare, controls) = (part(*b"fpgm"), part(*b"prep"), part(*b"cvt "));
        let maxp = tables.get(*b"maxp")?.bytes;
        let limit = |at: usize| Some(u16::from_be_bytes(*maxp.get(at..)?.first_chunk()?));
        let program = Program { functions, prepare, controls, twilight: limit(16)?, storage: limit(18)?, set };
        Machine::prepared(program, face.upm, size, raster)
    }

    /// 面 `face` のグリフ `glyph` の、em が `ppem` 画素の大きさの命令が決める送り幅の画素の数 (GDI の白黒の描画の幅)。
    ///
    /// 表 hdmx の記録、次に表 LTSH がその大きさから比例すると書くグリフは比例、どちらも無ければ命令を実行する (記録は LTSH より先:
    /// 50 画素の Segoe UI の「'」「H」「X」は比例と 1 画素違う記録の値になる)。
    ///
    /// Windows 実機 (guest/dwgdiseg.golden)。ビットマップは MS PGothic の一部のかなで比例の幅と違う。
    ///
    /// # 契約
    /// - 拒む: 表か輪郭を読めないか、命令を実行できなければ `None`
    /// - 後: hdmx・LTSH・埋め込みのビットマップ・命令の順で決まる送り幅 @test(the_instructed_advances_agree_with_the_device_table) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
    #[must_use]
    pub fn instructed_advance(&self, face: &Face, glyph: u16, size: Ppem) -> Option<u16> {
        let ppem = u16::try_from(size.tall).ok()?;
        if let Some(width) = self.device_advance(face, glyph, u32::from(ppem)) {
            return Some(u16::from(width));
        }
        if self.linear_from(face, glyph).is_some_and(|from| u16::from(from) <= ppem) {
            let advance = u64::from(*face.advances.get(usize::from(glyph)).or_else(|| face.advances.last())?);
            let twice = advance.checked_mul(u64::from(ppem))?.checked_mul(2)?.checked_add(u64::from(face.upm))?;
            return u16::try_from(twice.checked_div(u64::from(face.upm).checked_mul(2)?)?).ok();
        }
        if let Some(strikes) = face.bitmaps.and_then(|index| self.strikes.get(index)) {
            match strikes.dots(u32::from(ppem), glyph) {
                Ok(dots) => return Some(u16::from(dots.advance)),
                Err(StrikeError::NoStrike | StrikeError::NoGlyph) => {}
                Err(StrikeError::Unreadable) => return None,
            }
        }
        let mut machine = self.machine(face, size, Set::Whole, Raster::Bilevel)?;
        self.fitted_glyph(face, &mut machine, glyph, 0)?;
        u16::try_from(machine.advance()?).ok()
    }

    /// グリフ `glyph` の命令を `machine` で実行した輪郭。複合のグリフは部品を先に実行して置き、全体の命令を実行する。
    fn fitted_glyph<'a>(&'a self, face: &Face, machine: &mut Machine<'a>, glyph: u16, depth: usize) -> Option<Vec<Vec<Point>>> {
        let bytes = self.record(face, glyph)?;
        if bytes.get(..2).is_some_and(|count| count == [0xFF, 0xFF]) {
            return self.fitted_composite(face, machine, glyph, depth);
        }
        let Written { left, contours, code } = self.program(face, glyph)?;
        let sides = self.sides(face, glyph, left)?;
        machine.fit(&contours, sides, code)
    }

    /// 複合のグリフ。USE_MY_METRICS の部品があれば、送り幅の両端はその部品の実行の後の値。
    fn fitted_composite<'a>(&'a self, face: &Face, machine: &mut Machine<'a>, glyph: u16, depth: usize) -> Option<Vec<Vec<Point>>> {
        (depth < 8).then_some(())?;
        let bytes = self.record(face, glyph)?;
        let composite = composite(bytes)?;
        let mut contours = Vec::new();
        let mut metrics = None;
        for part in &composite.parts {
            let fitted = self.fitted_glyph(face, machine, part.glyph, depth.checked_add(1)?)?;
            if part.own_metrics {
                metrics = Some(machine.ends_of_advance()?);
            }
            contours.extend(machine.placed(fitted, part)?);
        }
        let sides = self.sides(face, glyph, composite.left)?;
        machine.join(&contours, sides, metrics, composite.code)
    }
}

#[cfg(test)]
pub mod tests;
