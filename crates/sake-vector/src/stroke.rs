//! 線の書式 (ID2D1StrokeStyle) の規則。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use crate::real::Real;

/// 端と点線の端 (D2D1_CAP_STYLE) と角 (D2D1_LINE_JOIN) の終わりの番号。
const LAST_SHAPE: u32 = 3;
/// 自分で決めた点線 (D2D1_DASH_STYLE_CUSTOM)。
const CUSTOM: u32 = 5;

/// 線の書式の記述 (D2D1_STROKE_STYLE_PROPERTIES) の 7 語。
pub type Properties = [u32; 7];

/// 線の書式。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Stroke {
    /// 始めの端。
    #[save(1)]
    pub start: u32,
    /// 終わりの端。
    #[save(2)]
    pub end: u32,
    /// 点線の端。
    #[save(3)]
    pub dash: u32,
    /// 角。
    #[save(4)]
    pub join: u32,
    /// 尖りの限り。
    #[save(5)]
    pub miter: Real,
    /// 点線の種類。
    #[save(6)]
    pub style: u32,
    /// 点線のずれ。
    #[save(7)]
    pub offset: Real,
    /// 点と間の長さ (線の幅の倍数)。
    #[save(8)]
    pub dashes: Vec<u32>,
    /// 線の変換の種類 (D2D1_STROKE_TRANSFORM_TYPE)。ID2D1Factory の書式は普通。
    #[save(9, absent = Transformed::Normal)]
    pub transform: Transformed,
}

/// 線の太さが変換を受ける仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Transformed {
    /// 太さも図形と同じ変換を受ける。
    #[save(1)]
    Normal,
    /// 太さは世界の変換を受けない。
    #[save(2)]
    Fixed,
    /// 変換や太さによらず 1 画素。
    #[save(3)]
    Hairline,
}

impl Transformed {
    /// D2D1_STROKE_TRANSFORM_TYPE の番号 `number` の種類。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None`
    /// - 後: 番号の種類 @test(sake::guests d2dfixed::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(number: u32) -> Option<Transformed> {
        match number {
            0 => Some(Transformed::Normal),
            1 => Some(Transformed::Fixed),
            2 => Some(Transformed::Hairline),
            _ => None,
        }
    }

    /// D2D1_STROKE_TRANSFORM_TYPE の番号。
    ///
    /// # 契約
    /// - 後: [`Transformed::of`] の逆 @test(sake::guests d2dfixed::the_default_host_matches_windows)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Transformed::Normal => 0,
            Transformed::Fixed => 1,
            Transformed::Hairline => 2,
        }
    }
}

/// 決まった点線 `style` の点と間の長さ。
///
/// # 契約
/// - 拒む: 決まった点線でなければ `None`
/// - 後: 実線は空、他は点と間の長さ @kani(d2d_stroke_styles) @test(sake::guests d2dfact::the_default_host_matches_windows)
#[must_use]
pub const fn pattern(style: u32) -> Option<&'static [Real]> {
    const DOT: Real = Real::ZERO;
    const LONG: Real = Real::of(2.0);
    match style {
        0 => Some(&[]),
        1 => Some(&[LONG, LONG]),
        2 => Some(&[DOT, LONG]),
        3 => Some(&[LONG, LONG, DOT, LONG]),
        4 => Some(&[LONG, LONG, DOT, LONG, DOT, LONG]),
        _ => None,
    }
}

/// 記述 `properties` と、点と間の長さの並び (`given` は NULL でないか、`count` は個数) で、線の書式を作れるか。
///
/// # 契約
/// - 後: 列挙の値が全て知っている番号で、自分で決めた点線なら並びが空でなく、決まった点線なら並びが NULL なら `true` (決まった点線は、NULL なら個数を見ず、NULL でない並びは 0 個でも断る)。尖りの限りとずれはどの値でもよい @kani(d2d_stroke_styles) @test(sake::guests d2dfact::the_default_host_matches_windows)
#[must_use]
pub const fn acceptable([start, end, dash, join, _, style, _]: Properties, given: bool, count: u32) -> bool {
    start <= LAST_SHAPE && end <= LAST_SHAPE && dash <= LAST_SHAPE && join <= LAST_SHAPE && style <= CUSTOM && given == (style == CUSTOM) && (style != CUSTOM || count != 0)
}

impl Stroke {
    /// 記述 `properties` と、自分で決めた点と間の長さ `custom` の書式。
    ///
    /// # 契約
    /// - 前: [`acceptable`] である @caller
    /// - 後: 記述の値をそのまま持ち、決まった点線は [`pattern`] の長さを持つ書式 @test(sake::guests d2dfact::the_default_host_matches_windows)
    #[must_use]
    pub fn new([start, end, dash, join, miter, style, offset]: Properties, custom: Vec<u32>) -> Stroke {
        let dashes = pattern(style).map(|dashes| dashes.iter().map(|dash| dash.bits()).collect()).absent(Absent::NotFound, custom);
        Stroke { start, end, dash, join, miter: Real::from_bits(miter), style, offset: Real::from_bits(offset), dashes, transform: Transformed::Normal }
    }
}

#[cfg(test)]
mod tests;
