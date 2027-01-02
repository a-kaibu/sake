//! 書体の実体の数の規則: 設計の寸法、GDI に合わせた寸法、勧める描画の方法。ゲストのメモリに触れない。
//!
//! 計算は全て単精度の小数で、Windows 実機 (guest/dwface.golden・dwmode.golden・dwedge.golden) に一致する。

use super::real::positive;
use sake_font::design::{Extent, behavior};
use crate::gdi::{BrokenTable, listed_line};
use sake_raster::single::trunc_i32;

/// 輪郭のまま描く大きさ (画素)。これ以上は DWRITE_RENDERING_MODE_OUTLINE。
const OUTLINED: f32 = 100.0;

/// GDI に合わせる最も小さい大きさ (画素): 2^-16。これより小さければ設計の寸法のまま (guest/dwedge.golden の edge)。
const SMALLEST: f32 = 1.0 / 65536.0;

/// 32 ビットの整数に収まらない最初の値: 2^31。CPU の変換 (cvttss2si) は、これ以上と NaN を 0x80000000 にする。
const BEYOND: f32 = 2_147_483_648.0;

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
    #[flux_rs::spec(fn(Self) -> u32{v: 2 <= v && v <= 6})]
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

/// 字の大きさと画素の比 (どちらも単精度の語)。掛けた値が画素の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizing {
    /// 字の大きさ。
    pub em: u32,
    /// 一つの大きさの単位あたりの画素。
    pub ratio: u32,
}

/// 頼まれた方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 描画の設定の方法 (0 は既定)。
    pub chosen: u32,
    /// 測り方 (DWRITE_MEASURING_MODE)。
    pub measuring: u32,
}

/// グリフの設計の寸法 (DWRITE_GLYPH_METRICS の並び)。横と縦のどちらを頼まれても同じ。
///
/// # 契約
/// - 後: 左の余白、送り幅、右の余白、上の余白、縦の送り、下の余白、縦の原点の高さ @kani(dwrite_design_metrics) @test(sake::guests dwface::the_default_host_matches_windows)
#[must_use]
pub fn design_metrics(extent: Extent) -> [i32; 7] {
    let [left, low, right, high] = extent.bounds.map(i32::from);
    let (width, height, top) = (i32::from(extent.width), i32::from(extent.height), i32::from(extent.top));
    let origin = top.wrapping_add(high);
    [left, width, width.wrapping_sub(right), top, height, height.wrapping_sub(origin).wrapping_add(low), origin]
}

/// 最も近い整数へ丸める (半分は上へ)。
///
/// # 契約
/// - 後: `value` + 0.5 を超えない最大の整数 @kani(dwrite_rounding)
#[must_use]
pub fn rounded(value: f32) -> f32 {
    (value + 0.5).floor()
}

/// 最も近い整数へ、途中で丸めずに丸める (半分は上へ)。[`rounded`] と違い、0.5 の直前の値は 0 になる。
///
/// # 契約
/// - 後: `value` と 0.5 の正確な和を超えない最大の整数 @kani(dwrite_rounding) @test(sake::guests dwedge::the_default_host_matches_windows)
#[must_use]
pub fn nearest(value: f32) -> f32 {
    let whole = value.floor();
    if value - whole >= 0.5 { whole + 1.0 } else { whole }
}

/// 変換の行列 `matrix` (DWRITE_MATRIX の並び) の、縦の向きの倍率。
///
/// # 契約
/// - 拒む: NaN を含む行列なら `None`
/// - 後: 点 (0, 1) の移る先の、ずらしを除いた長さ。横の行の無限大は 0 との積で NaN になる @test(sake::guests dwedge::the_default_host_matches_windows)
#[must_use]
pub fn stretched(matrix: [u32; 6]) -> Option<f32> {
    let matrix = matrix.map(f32::from_bits);
    if matrix.iter().any(|value| value.is_nan()) {
        return None;
    }
    let [across_x, across_y, down_x, down_y, ..] = matrix;
    let (x, y) = (across_x * 0.0 + down_x, across_y * 0.0 + down_y);
    Some((x * x + y * y).sqrt())
}

/// GDI に合わせた寸法を出せない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsnapped {
    /// 大きさか比が 0 より大きくない。
    Sizing,
    /// VDMX の表が読めない。
    Table,
}

/// 画素の大きさへの合わせ方: 一つの画素の em の単位の数。
#[derive(Clone, Copy)]
struct Snap {
    /// 一つの画素の em の単位の数。
    scale: f32,
}

impl Snap {
    /// em の単位 `unit` の書体の `pixels` 画素の大きさ。0 に近い大きさ ([`SMALLEST`]) と無限大は合わせないので `None`。
    fn new(unit: u16, pixels: f32) -> Option<Snap> {
        let scale = f32::from(unit) / pixels;
        // 非数の大きさは合わせる側に残り、全ての値が 0 になる (guest/dwedge)。
        if pixels < SMALLEST || scale == 0.0 { None } else { Some(Snap { scale }) }
    }

    /// 画素の数 `count` の em の単位の数。32 ビットの整数に収まらない値と NaN は 0。
    fn units(self, count: f32) -> u16 {
        let made = rounded(count * self.scale);
        let [low, high, ..] = if made.abs() < BEYOND { trunc_i32(made) } else { i32::MIN }.to_le_bytes();
        u16::from_le_bytes([low, high])
    }

    /// em の単位の数 `value` を画素の整数へ丸めて、em の単位へ戻した数。
    fn value(self, value: f32) -> u16 {
        self.units(rounded(value / self.scale))
    }
}

/// [`gdi_metrics`] と同じ大きさで、符号のある em の単位の値 `places` を画素の整数に合わせる。
///
/// # 契約
/// - 後: 合わせる大きさなら、各々を画素の整数へ丸めて em の単位へ戻した値。合わせない大きさはそのまま @test(tests::places_snap_to_whole_pixels) @test(sake::guests dwgca::the_default_host_matches_windows)
#[must_use]
pub fn gdi_places<const N: usize>(places: [u16; N], unit: u16, sizing: Sizing, stretch: f32) -> [u16; N] {
    let pixels = f32::from_bits(sizing.em) * f32::from_bits(sizing.ratio) * stretch;
    let Some(snap) = Snap::new(unit, pixels) else { return places };
    places.map(|value| snap.value(f32::from(value.cast_signed())))
}

/// 大きさと画素の比 `sizing`、縦の倍率 `stretch` の GDI に合わせた寸法 (DWRITE_FONT_METRICS の並び)。
///
/// # 契約
/// - 拒む: 大きさか比が 0 より大きくなければ [`Unsnapped::Sizing`]。読めない VDMX の表 `vdmx` なら [`Unsnapped::Table`]
/// - 後: em の単位の数はそのまま、VDMX の表にある上がりと下がり ([`listed_line`]) はその画素の数を em の単位へ戻して丸めた値、他は画素の整数へ丸めて em の単位へ戻し、また丸めた値。0 に近い大きさ ([`SMALLEST`]) と無限大の大きさは設計の寸法のまま。32 ビットの整数に収まらない値と NaN は 0 @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
pub fn gdi_metrics(metrics: [u16; 10], sizing: Sizing, stretch: f32, vdmx: Option<&[u8]>) -> Result<[u16; 10], Unsnapped> {
    let Sizing { em, ratio } = sizing;
    if !positive(em) || !positive(ratio) {
        return Err(Unsnapped::Sizing);
    }
    let [unit, ascent, descent, gap, capital, small, under, under_thick, strike, strike_thick] = metrics;
    let pixels = f32::from_bits(em) * f32::from_bits(ratio) * stretch;
    let Some(snap) = Snap::new(unit, pixels) else { return Ok(metrics) };
    let listed = listed_line(vdmx, pixels).map_err(|BrokenTable| Unsnapped::Table)?;
    let size = |value: u16| snap.value(f32::from(value));
    let place = |value: u16| snap.value(f32::from(value.cast_signed()));
    let (above, below) = match listed {
        Some((above, below)) => (snap.units(f32::from(above)), snap.units(f32::from(below))),
        None => (size(ascent), size(descent)),
    };
    Ok([unit, above, below, place(gap), size(capital), size(small), place(under), size(under_thick), place(strike), size(strike_thick)])
}

/// 大きさと画素の比 `sizing`、測り方と描画の設定の方法 `asked` に勧める描画の方法 (DWRITE_RENDERING_MODE)。
///
/// # 契約
/// - 拒む: 100 画素より小さく、測り方が 0 から 2 の他なら `None`
/// - 後: 設定が既定 (0) でなければその方法。100 画素以上は輪郭。GDI の測り方はそれぞれの GDI の方法。自然な測り方は、丸めて 1 画素以上で、gasp の行が縦も滑らかにする印を持てば縦横とも滑らか、他は横だけ @kani(dwrite_recommended_modes) @kani(dwrite_natural_modes) @test(sake::guests dwmode::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
#[must_use]
pub fn recommended(asked: Asked, sizing: Sizing, gasp: &[u8]) -> Option<u32> {
    let (Asked { chosen, measuring }, Sizing { em, ratio }) = (asked, sizing);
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
            0 if u16::try_from(trunc_i32(nearest(pixels))).ok().filter(|pixels| *pixels > 0).and_then(|pixels| behavior(gasp, pixels)).is_some_and(|flags| flags & SYMMETRIC != 0) => Mode::NaturalSymmetric,
            0 => Mode::Natural,
            1 => Mode::GdiClassic,
            2 => Mode::GdiNatural,
            _ => return None,
        }
    };
    Some(mode.number())
}

#[cfg(test)]
mod tests;
