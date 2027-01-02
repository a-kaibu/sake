//! 模した太字と斜体の書体の字の寸法と輪郭の点。guest/dwsimoutline.golden で測った。
//!
//! 斜体の模倣は、高さ y (上向き) の点を右へ y * 87 / 256 ずらす。輪郭の点は em の単位の 1/64 に丸める (半分は上へ)。
//! 太字の模倣は、送りと箱を em の単位の 1/50 (最も近い整数、半分は上へ) だけ右と上へ広げる (256 の MS Gothic は 5、2048 の Lucida Console は 41)。

use sake_font::design::Extent;
use sake_num::Clamped as _;

use super::matching::{BOLD, OBLIQUE};

#[cfg(test)]
mod tests;

/// 斜体の模倣の傾きの分子。分母は 256。
const SLANT: i32 = 87;
/// 傾きを 1/64 の単位で表した数 (87 * 64 / 256)。
const SLANT_SIXTY_FOURTHS: f32 = 21.75;
/// 太字の模倣が広げる分は、em の単位をこの数で割った数。
const BOLDNESS: u16 = 50;

/// 斜体の模倣が、高さ `high` (em の単位、上向き) の点を右へずらす長さ (em の単位)。
///
/// # 契約
/// - 後: `high` * 87 / 256 を 1/64 の単位で最も近い値 (半分は上へ) に丸めた長さ @test(sake_dwrite_core::simulate::tests::the_shift_is_the_nearest_sixty_fourth) @test(sake::guests dwsimoutline::the_default_host_matches_windows)
#[must_use]
pub fn shift(high: i16) -> f32 {
    // 1/64 の単位の長さ high * 87 / 4。単精度で正しく表せる大きさ。
    (f32::from(high) * SLANT_SIXTY_FOURTHS + 0.5).floor() / 64.0
}

/// 太字の模倣が、em を `unit` に分ける書体の送りと箱に足す長さ (em の単位)。
///
/// # 契約
/// - 後: `unit` / 50 に最も近い整数 (半分は上へ) @test(sake_dwrite_core::simulate::tests::boldness_is_a_fiftieth_of_the_em) @test(sake::guests dwsimoutline::the_default_host_matches_windows)
#[must_use]
pub const fn widening(unit: u16) -> u16 {
    unit.saturating_add(BOLDNESS.wrapping_div(2)).wrapping_div(BOLDNESS)
}

/// 箱の端の高さ `high` のずれ (em の単位、切り捨て)。
fn leaned(edge: i16, high: i16) -> i16 {
    let moved = i32::from(high).saturating_mul(SLANT).div_euclid(256).saturating_add(i32::from(edge));
    i16::clamped(moved)
}

/// 縦に寝かせた字の斜体の模倣が、横の位置 `across` の分下げた高さ (em の単位、下げる長さは切り捨て)。
fn lowered(high: i16, across: i16) -> i16 {
    let moved = i32::from(high).saturating_sub(i32::from(across).saturating_mul(SLANT).div_euclid(256));
    i16::clamped(moved)
}

/// 模倣する書体と組み方。
#[derive(Clone, Copy, Debug)]
pub struct Simulated {
    /// DWRITE_FONT_SIMULATIONS。
    pub simulations: u32,
    /// em の設計の単位の数。
    pub unit: u16,
    /// 縦に寝かせて組むか。
    pub sideways: bool,
}

/// em を `unit` に分ける書体の、模倣 `simulations` をした字の寸法。
///
/// # 契約
/// - 後: 太字は、輪郭のあるグリフの送り・高さ・箱の右と上を広げる。続けて斜体は、横向きに組むなら箱の左右を下と上の端の高さの分ずらし、縦に寝かせるなら (`sideways`) 箱の上下を左右の端の位置の分下げて、原点も送りの半分の分下げる @test(sake_dwrite_core::simulate::tests::simulations_move_only_their_edges) @test(sake::guests dwsimoutline::the_default_host_matches_windows)
#[must_use]
pub fn extent(mut of: Extent, Simulated { simulations, unit, sideways }: Simulated) -> Extent {
    let [left, low, right, high] = of.bounds;
    let empty = left == right && low == high;
    if empty {
        return of;
    }
    if simulations & BOLD != 0 {
        let wider = widening(unit);
        let [left, low, right, high] = of.bounds;
        of.width = of.width.saturating_add(wider);
        of.height = of.height.saturating_add(wider);
        of.bounds = [left, low, right.saturating_add_unsigned(wider), high.saturating_add_unsigned(wider)];
    }
    if simulations & OBLIQUE != 0 {
        let [left, low, right, high] = of.bounds;
        if sideways {
            let [low, high] = [lowered(low, right), lowered(high, left)];
            let origin = i32::from(of.top).saturating_add(i32::from(of.bounds[3])).saturating_sub(i32::from(of.width).saturating_mul(SLANT) >> 9);
            of.top = i16::clamped(origin.saturating_sub(i32::from(high)));
            of.bounds = [left, low, right, high];
        } else {
            of.bounds = [leaned(left, low), low, leaned(right, high), high];
        }
    }
    of
}
