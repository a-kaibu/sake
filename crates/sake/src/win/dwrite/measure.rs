//! 書体の実体の数の規則: 設計の寸法、GDI に合わせた寸法、勧める描画の方法。ゲストのメモリに触れない。
//!
//! 計算は全て単精度の小数で、Windows 実機 (guest/dwface.golden・dwmode.golden・dwedge.golden) に一致する。

use super::real::positive;
use crate::win::gdi32::text::design::Extent;
use crate::win::gdi32::text::ttf::Reader;
use crate::win::single::trunc_i32;

/// 輪郭のまま描く大きさ (画素)。これ以上は DWRITE_RENDERING_MODE_OUTLINE。
const OUTLINED: f32 = 100.0;

/// DWRITE_RENDERING_MODE の古い番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// GDI_CLASSIC。
    GdiClassic,
    /// GDI_NATURAL。
    GdiNatural,
    /// NATURAL。
    Natural,
    /// NATURAL_SYMMETRIC。
    NaturalSymmetric,
    /// OUTLINE。
    Outline,
}

impl Mode {
    /// 番号。
    ///
    /// # 契約
    /// - 後: DWRITE_RENDERING_MODE の番号 @kani(dwrite_recommended_modes)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn number(self) -> u32 {
        match self {
            Mode::GdiClassic => 2,
            Mode::GdiNatural => 3,
            Mode::Natural => 4,
            Mode::NaturalSymmetric => 5,
            Mode::Outline => 6,
        }
    }
}

/// グリフの設計の寸法 (DWRITE_GLYPH_METRICS の並び)。横と縦のどちらを頼まれても同じ。
///
/// # 契約
/// - 後: 左の余白、送り幅、右の余白、上の余白、縦の送り、下の余白、縦の原点の高さ @kani(dwrite_design_metrics) @test(sake::guests dwface::the_default_host_matches_windows)
///
/// 篩型で絞らない: 16 ビットの値の和は 32 ビットに収まる
#[flux_rs::spec(fn(Extent) -> [i32; 7])]
pub(super) fn design_metrics(extent: Extent) -> [i32; 7] {
    let [left, low, right, high] = extent.bounds.map(i32::from);
    let (width, height, top) = (i32::from(extent.width), i32::from(extent.height), i32::from(extent.top));
    let origin = top.wrapping_add(high);
    [left, width, width.wrapping_sub(right), top, height, height.wrapping_sub(origin).wrapping_add(low), origin]
}

/// 最も近い整数へ丸める (半分は上へ)。
///
/// # 契約
/// - 後: `value` + 0.5 を超えない最大の整数 @kani(dwrite_rounding)
///
/// 篩型で絞らない: 値はどの値でも (無限大と NaN はそのまま)
#[flux_rs::spec(fn(f32) -> f32)]
fn rounded(value: f32) -> f32 {
    (value + 0.5).floor()
}

/// 大きさ `em`、画素の比 `ratio` の GDI に合わせた寸法 (DWRITE_FONT_METRICS の並び)。
///
/// # 契約
/// - 拒む: 大きさか比が 0 より大きくなければ `None`
/// - 後: em の単位の数はそのまま、他の九つは画素の整数へ丸めて em の単位へ戻し、また丸めた値 @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数の語はどの値でも (範囲を確かめる)
#[flux_rs::spec(fn([u16; 10], u32, u32) -> Option<[u16; 10]>)]
pub(super) fn gdi_metrics(metrics: [u16; 10], em: u32, ratio: u32) -> Option<[u16; 10]> {
    if !positive(em) || !positive(ratio) {
        return None;
    }
    let [unit, ascent, descent, gap, capital, small, under, under_thick, strike, strike_thick] = metrics;
    let scale = f32::from(unit) / (f32::from_bits(em) * f32::from_bits(ratio));
    if scale == 0.0 {
        return Some(metrics);
    }
    let snapped = |value: f32| {
        let [low, high, ..] = trunc_i32(rounded(rounded(value / scale) * scale)).to_le_bytes();
        u16::from_le_bytes([low, high])
    };
    let size = |value: u16| snapped(f32::from(value));
    let place = |value: u16| snapped(f32::from(value.cast_signed()));
    Some([unit, size(ascent), size(descent), place(gap), size(capital), size(small), place(under), size(under_thick), place(strike), size(strike_thick)])
}

/// gasp の表 `table` の、大きさ `pixels` の行の振る舞いの印。
///
/// # 契約
/// - 拒む: 表が読めないか、どの行の範囲にも入らなければ `None`
/// - 後: 上限が `pixels` 以上の初めの行の印 @test(the_ranges_give_their_behavior)
///
/// 篩型で絞らない: 表はどの並びでも (確かめて読む)
#[flux_rs::spec(fn(&[u8], u16) -> Option<u16>)]
fn behavior(table: &[u8], pixels: u16) -> Option<u16> {
    let table = Reader { bytes: table };
    for index in 0..usize::from(table.u16(2)?) {
        let at = index.checked_mul(4)?.checked_add(4)?;
        if pixels <= table.u16(at)? {
            return table.u16(at.checked_add(2)?);
        }
    }
    None
}

/// 大きさ `em`、画素の比 `ratio`、測り方 `measuring` に勧める描画の方法 (DWRITE_RENDERING_MODE)。`chosen` は描画の設定の方法。
///
/// # 契約
/// - 拒む: 100 画素より小さく、測り方が 0 から 2 の他なら `None`
/// - 後: 設定が既定 (0) でなければその方法。100 画素以上は輪郭。GDI の測り方はそれぞれの GDI の方法。自然な測り方は、gasp の行が縦も滑らかにする印を持てば縦横とも滑らか、他は横だけ @kani(dwrite_recommended_modes) @test(sake::guests dwmode::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数の語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, (u32, u32), u32, &[u8]) -> Option<u32>)]
pub(super) fn recommended(chosen: u32, (em, ratio): (u32, u32), measuring: u32, gasp: &[u8]) -> Option<u32> {
    /// gasp の、縦も滑らかにする印。
    const SYMMETRIC: u16 = 8;
    if chosen != 0 {
        return Some(chosen);
    }
    let pixels = f32::from_bits(em) * f32::from_bits(ratio);
    let mode = if pixels >= OUTLINED {
        Mode::Outline
    } else {
        match measuring {
            0 if pixels > 0.0 && u16::try_from(trunc_i32(rounded(pixels))).ok().and_then(|pixels| behavior(gasp, pixels)).is_some_and(|flags| flags & SYMMETRIC != 0) => Mode::NaturalSymmetric,
            0 => Mode::Natural,
            1 => Mode::GdiClassic,
            2 => Mode::GdiNatural,
            _ => return None,
        }
    };
    Some(mode.number())
}

#[cfg(test)]
mod tests {
    use super::behavior;

    /// 大きさは、上限が足りる初めの行に入る。
    #[test]
    fn the_ranges_give_their_behavior() {
        let table = [0, 1, 0, 2, 0, 9, 0, 10, 0, 20, 0, 5];
        assert_eq!([0, 9, 10, 20, 21].map(|pixels| behavior(&table, pixels)), [Some(10), Some(10), Some(5), Some(5), None]);
        assert_eq!(behavior(&[0, 1], 9), None);
    }
}
