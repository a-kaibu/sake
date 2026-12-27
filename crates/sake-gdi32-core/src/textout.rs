//! TextOut と ExtTextOut の判断と計算: 長さの道、文字の符号、揃え、TA_UPDATECP の位置、選択肢の矩形と進みの列、画素の印。

use sake_font::cleartype::{self, Levels};
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};

use crate::surface::{Area, Depth, Quad, Rgb, from_raw, to_raw};
use crate::typeset::{Marks, Pace};

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

/// ETO_OPAQUE: 渡した矩形を背景の色で塗る。
pub const OPAQUE: u32 = 2;
/// ETO_CLIPPED: 渡した矩形で文字を切る。
pub const CLIPPED: u32 = 4;
/// ETO_GLYPH_INDEX: 文字列は面のグリフの番号。
pub const GLYPH_INDEX: u32 = 0x10;
/// ETO_IGNORELANGUAGE: 文字の並べ替えをしない。
pub const IGNORE_LANGUAGE: u32 = 0x1000;
/// ETO_PDY: 進みの列は横と上への組。
pub const PAIRS: u32 = 0x2000;
/// 答えも画素も変えない選択肢: 1 と、ETO_NUMERICSLOCAL・ETO_NUMERICSLATIN と、ETO_REVERSE_INDEX_MAP。
const IDLE: u32 = 0x1_0C01;

/// TextOutA が長さで決める道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextLength {
    /// 上位のビットが立った長さ (負の長さ)。
    Negative,
    /// 長さ 0 で、ビットマップを選んだメモリ DC が SYSTEM_FONT か DEFAULT_GUI_FONT を選んでいる: 何も読まず TRUE。
    Skip,
    /// 文字列を読んで描く (長さ 0 でも、他のフォントはメモリのフォントかを確かめる)。
    Draw,
}

/// TextOutA の長さの道を決める。`stock_memory_dc` はビットマップを選んだメモリ DC が SYSTEM_FONT か
/// DEFAULT_GUI_FONT を選んでいるか。
///
/// # 契約
/// - 後: 上位のビットが立てば Negative、長さ 0 で `stock_memory_dc` なら Skip、他は Draw @kani(gdi_text_length) @test(sake::guests gditextzero::the_default_host_matches_windows)
#[must_use]
pub const fn text_length(len: u32, stock_memory_dc: bool) -> TextLength {
    if len.cast_signed() < 0 {
        TextLength::Negative
    } else if len == 0 && stock_memory_dc {
        TextLength::Skip
    } else {
        TextLength::Draw
    }
}

/// メモリのフォントで描く A の関数のバイトを符号位置にする (測ったのは ASCII)。
///
/// # 契約
/// - 拒む: 0x20 から 0x7E でないバイトがあれば `None` @test(only_printable_ascii_becomes_codes)
#[must_use]
pub fn ascii_codes(bytes: &[u8]) -> Option<Vec<u32>> {
    bytes.iter().map(|&byte| (0x20..=0x7E).contains(&byte).then(|| u32::from(byte))).collect()
}

/// 機械のフォントで描けない UTF-16 の単位の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitRefusal {
    /// 制御文字 (0x00-0x1F・0x7F)。
    Control,
    /// サロゲート。
    Surrogate,
}

/// 機械のフォントで描く W の関数の単位の符号位置。
///
/// # 契約
/// - 拒む: 制御文字は [`UnitRefusal::Control`]、サロゲートは [`UnitRefusal::Surrogate`] @test(control_and_surrogate_units_are_refused)
pub fn unit_code(unit: u16) -> Result<u32, UnitRefusal> {
    match unit {
        0..=0x1F | 0x7F => Err(UnitRefusal::Control),
        0xD800..=0xDFFF => Err(UnitRefusal::Surrogate),
        _ => Ok(u32::from(unit)),
    }
}

/// TA_UPDATECP の DC は現在の位置から、他は渡した位置から描く。
///
/// # 契約
/// - 後: `align` の 1 のビットが立てば `current`、他は `at` @test(the_current_position_is_used_only_when_asked)
#[must_use]
pub fn origin(align: u32, current: Point<i32>, at: Point<i64>) -> Point<i64> {
    if updates_position(align) { Point { x: i64::from(current.x), y: i64::from(current.y) } } else { at }
}

/// TA_UPDATECP か。
///
/// # 契約
/// - 後: 1 のビット @test(the_current_position_is_used_only_when_asked)
#[must_use]
pub const fn updates_position(align: u32) -> bool {
    align & 1 != 0
}

/// 揃えを適用した描画の起点 (左上天揃えの位置)。`extent` は文字列の幅と行の高さ、`ascent` は行の上の高さ。
///
/// # 契約
/// - 後: 右揃えは幅、中央は幅の半分 (奇数の幅は大きい方)、下は高さ、基線は上がりだけ戻った起点 @kani(gdi_text_aligned)
#[must_use]
pub const fn aligned(align: u32, at: Point<i64>, extent: Size<i64>, ascent: i64) -> Point<i64> {
    // TA_LEFT 0・TA_RIGHT 2・TA_CENTER 6、TA_TOP 0・TA_BOTTOM 8・TA_BASELINE 24。
    let x = match align & 6 {
        2 => at.x.wrapping_sub(extent.width),
        6 => at.x.wrapping_add(extent.width.wrapping_neg() >> 1),
        _ => at.x,
    };
    let y = match align & 0x18 {
        0x08 => at.y.wrapping_sub(extent.height),
        0x18 => at.y.wrapping_sub(ascent),
        _ => at.y,
    };
    Point { x, y }
}

/// TA_UPDATECP で文字列を描いた後の現在の位置。`start` は揃えた後の左端と揃える前の縦の位置、`end` は終わりのペン。
///
/// # 契約
/// - 拒む: 移した位置が 32 ビットに収まらなければ `None` @test(the_position_follows_the_horizontal_alignment)
/// - 後: 左揃えは終わりのペンへ、右揃えは始まりのペンへ移し、中央は横を `current` のまま変えない @test(the_position_follows_the_horizontal_alignment) @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests defdraw::the_default_host_matches_windows)
#[must_use]
pub fn advanced(align: u32, start: Point<i64>, end: Size<i64>, current: Point<i32>) -> Option<Point<i32>> {
    let x = match align & 6 {
        0 => start.x.wrapping_add(end.width),
        2 => start.x,
        _ => i64::from(current.x),
    };
    Some(Point { x: i32::try_from(x).ok()?, y: i32::try_from(start.y.wrapping_add(end.height)).ok()? })
}

/// 論理の (0, 0) と (1, 1) が移る装置の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapped {
    /// (0, 0) の移る位置。
    pub from: Point<i64>,
    /// (1, 1) の移る位置。
    pub to: Point<i64>,
}

/// 論理の (0, 0) と (1, 1) が移る装置の位置が、ずらすだけの写像なら、そのずれ。
///
/// # 契約
/// - 後: 拡大があれば `None`、他は原点の移る位置 @test(only_a_translation_has_an_offset)
#[must_use]
pub fn unit_offset(Mapped { from, to }: Mapped) -> Option<Point<i64>> {
    (to.x.wrapping_sub(from.x) == 1 && to.y.wrapping_sub(from.y) == 1).then_some(from)
}

/// 矩形を `by` だけずらす。
///
/// # 契約
/// - 後: 四つの辺を同じだけずらす @test(shifting_back_restores_the_area)
#[must_use]
pub const fn shifted(area: Area, by: Point<i64>) -> Area {
    Area { left: area.left.wrapping_add(by.x), top: area.top.wrapping_add(by.y), right: area.right.wrapping_add(by.x), bottom: area.bottom.wrapping_add(by.y) }
}

/// ExtTextOut の選択肢に、測っていないものがあるか。
///
/// # 契約
/// - 後: 知っている選択肢の他のビットがあれば偽 @test(only_known_options_are_measured)
#[must_use]
pub const fn options_known(options: u32) -> bool {
    options & !(OPAQUE | CLIPPED | GLYPH_INDEX | IGNORE_LANGUAGE | PAIRS | IDLE) == 0
}

/// ゲストの RECT の四つの語 (二つの角)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corners {
    /// 一つ目の角の横。
    pub x0: u32,
    /// 一つ目の角の縦。
    pub y0: u32,
    /// 二つ目の角の横。
    pub x1: u32,
    /// 二つ目の角の縦。
    pub y1: u32,
}

/// ゲストの RECT の四つの語から矩形を作る。
///
/// # 契約
/// - 後: 角はどちらの順でも、左上が小さい矩形 @test(the_corners_come_out_ordered)
#[must_use]
pub fn rectangle(Corners { x0, y0, x1, y1 }: Corners) -> Area {
    let [x0, y0, x1, y1] = [x0, y0, x1, y1].map(|word| i64::from(word.cast_signed()));
    Area { left: x0.min(x1), top: y0.min(y1), right: x0.max(x1), bottom: y0.max(y1) }
}

/// 長さ `len` の文字列の進みの列のバイト数。`pairs` (ETO_PDY) なら一文字に二つ。
///
/// # 契約
/// - 拒む: 溢れれば `None` @test(the_steps_are_read_as_written)
#[must_use]
pub fn pace_bytes(len: u32, pairs: bool) -> Option<usize> {
    let each = if pairs { 8 } else { 4 };
    usize::try_from(len).ok()?.checked_mul(each)
}

/// 読んだ進みの列のバイトを、文字ごとの進みにする。
///
/// # 契約
/// - 後: ETO_PDY なら横と上への組、他は横の進み @test(the_steps_are_read_as_written)
#[must_use]
pub fn pace_of(bytes: &[u8], options: u32) -> Pace {
    let steps: Vec<i32> = bytes.as_chunks::<4>().0.iter().map(|word| i32::from_le_bytes(*word)).collect();
    if options & PAIRS == 0 { Pace::Across(steps) } else { Pace::Pairs(steps.as_chunks::<2>().0.to_vec()) }
}

/// 起点 `origin` に置いた文字の画素の印が、矩形 `bounds` に一つでも掛かるか。
///
/// # 契約
/// - 後: 掛かる印があれば真 @test(a_mark_is_reached_where_it_lies)
#[must_use]
pub fn reaches(marks: &Marks, bounds: &Area, origin: Point<i64>) -> bool {
    let on = |&(x, y): &(i64, i64)| {
        let (x, y) = (x.wrapping_add(origin.x), y.wrapping_add(origin.y));
        x >= bounds.left && x < bounds.right && y >= bounds.top && y < bounds.bottom
    };
    match marks {
        Marks::Solid(set) => set.iter().any(on),
        Marks::Blended(map) => map.keys().any(on),
    }
}

/// 面の一画素に書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    /// 変えない。
    Keep,
    /// 文字の色で書く。
    Ink,
    /// 三色の濃さで混ぜる。
    Mix(Levels),
}

/// 面の画素と、印を置いた起点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pixel {
    /// 画素の位置。
    pub at: Point<i64>,
    /// 印の起点。
    pub origin: Point<i64>,
}

/// 起点 `origin` に置いた印のうち、面の画素 `at` に書くもの。
///
/// # 契約
/// - 後: 印の無い画素は [`Stroke::Keep`] @test(a_mark_is_reached_where_it_lies)
#[must_use]
pub fn stroke_at(marks: &Marks, Pixel { at, origin }: Pixel) -> Stroke {
    let inside = (at.x.wrapping_sub(origin.x), at.y.wrapping_sub(origin.y));
    match marks {
        Marks::Solid(set) if set.contains(&inside) => Stroke::Ink,
        Marks::Solid(_) => Stroke::Keep,
        Marks::Blended(map) => map.get(&inside).map(|levels| Stroke::Mix(*levels)).absent(Absent::NotFound, Stroke::Keep),
    }
}

/// 三色の濃さで混ぜた生の画素の値。
///
/// # 契約
/// - 拒む: 24 ビットと 32 ビットの他の深さは測っていないので `None` @test(only_direct_colour_depths_are_mixed)
/// - 後: [`cleartype::mix`] で混ぜた色の生の画素 @test(sake::guests textsys::the_default_host_matches_windows)
#[must_use]
pub fn mixed(depth: Depth, palette: &[Quad], ink: Rgb, old: u32, levels: Levels) -> Option<u32> {
    match depth {
        Depth::Rgb24 | Depth::Rgb32 => {}
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 | Depth::Rgb555 | Depth::Rgb565 => return None,
    }
    let under = from_raw(old, depth, palette)?;
    to_raw(cleartype::mix(ink, under, levels), depth, palette)
}
