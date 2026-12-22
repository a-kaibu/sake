//! 線の書式 (ID2D1StrokeStyle) の規則。

use crate::win::real::Real;

/// 端と点線の端 (D2D1_CAP_STYLE) と角 (D2D1_LINE_JOIN) の終わりの番号。
const LAST_SHAPE: u32 = 3;
/// 自分で決めた点線 (D2D1_DASH_STYLE_CUSTOM)。
const CUSTOM: u32 = 5;

/// 線の書式の記述 (D2D1_STROKE_STYLE_PROPERTIES) の 7 語。
pub(super) type Properties = [u32; 7];

/// 線の書式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stroke {
    /// 始めの端。
    pub(super) start: u32,
    /// 終わりの端。
    pub(super) end: u32,
    /// 点線の端。
    pub(super) dash: u32,
    /// 角。
    pub(super) join: u32,
    /// 尖りの限り。
    pub(super) miter: Real,
    /// 点線の種類。
    pub(super) style: u32,
    /// 点線のずれ。
    pub(super) offset: Real,
    /// 点と間の長さ (線の幅の倍数)。
    pub(super) dashes: Vec<u32>,
}

/// 決まった点線 `style` の点と間の長さ。
///
/// # 契約
/// - 拒む: 決まった点線でなければ `None`
/// - 後: 実線は空、他は点と間の長さ @kani(d2d_stroke_styles) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<&[Real]>)]
pub(super) const fn pattern(style: u32) -> Option<&'static [Real]> {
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
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn([u32; 7], bool, u32) -> bool)]
pub(super) const fn acceptable([start, end, dash, join, _, style, _]: Properties, given: bool, count: u32) -> bool {
    start <= LAST_SHAPE && end <= LAST_SHAPE && dash <= LAST_SHAPE && join <= LAST_SHAPE && style <= CUSTOM && given == (style == CUSTOM) && (style != CUSTOM || count != 0)
}

impl Stroke {
    /// 記述 `properties` と、自分で決めた点と間の長さ `custom` の書式。
    ///
    /// # 契約
    /// - 前: [`acceptable`] である @caller
    /// - 後: 記述の値をそのまま持ち、決まった点線は [`pattern`] の長さを持つ書式 @test(sake::guests d2dfact::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (写すだけ)
    #[flux_rs::spec(fn([u32; 7], Vec<u32>) -> Self)]
    pub(super) fn new([start, end, dash, join, miter, style, offset]: Properties, custom: Vec<u32>) -> Stroke {
        let dashes = pattern(style).map_or(custom, |dashes| dashes.iter().map(|dash| dash.bits()).collect());
        Stroke { start, end, dash, join, miter: Real::from_bits(miter), style, offset: Real::from_bits(offset), dashes }
    }
}
