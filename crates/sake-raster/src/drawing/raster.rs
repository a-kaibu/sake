//! Direct3D 9 の三角形の画素。装置にも状態にも依らない規則だけを持つ。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d9draw.golden の面の全体のハッシュと一致):
//! - 頂点の位置は 1/256 画素へ、半分は偶数へ丸める。画素の中心は整数の位置で、辺の上の中心は上の辺か左の辺だけが持つ。
//! - 色は 1 を全てとする単精度で、三頂点の平面 ([`Plane`])、テクスチャの標本 ([`super::sample`]) からの変調、混ぜの順に求め、最後に
//!   一度だけ 8 ビットへ、半分は偶数へ丸める。描いた画素の X のバイトは 0 になり、アルファのある面の混ぜは [`whole::layered`]
//!   (guest/d3d9shade.golden)。

use sake_save::Save;
mod outline;

pub(crate) use self::outline::{Outline};
use self::outline::{inside, host_range};

mod canvas;

pub(super) use self::canvas::{Canvas};

mod source;

use self::source::Source;

mod blend;

pub use self::blend::{Blend};
pub(super) use self::blend::{shares};
pub(super) use self::blend::nearest_byte;
use self::blend::{enough, passing, share, blended, blend_share};

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use self::columns::Columns;
pub use self::mesh::{Mesh, Triangle};
pub use self::trace::Trace;
pub use self::dot::Dot;
use self::pieces::{Piece, Spot};
use super::plane::Plane;
use super::sample::{Sheet, Texture};
use sake_mem::guest::host_len;
use crate::division::{ceil_div, floor_div};
use crate::geom::{Point, Rect, edge};
use crate::single::nearest_f32;

/// 位置の端数の細かさ (1 画素の分け方)。
const GRID: i64 = 256;

/// 画素の四つの値 (青・緑・赤・アルファの順、面の並びと同じ)。
pub type Channels<T> = [T; 4];

/// 描く先に置いた頂点。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Corner {
    /// 横の位置 (1/[`GRID`] 画素)。
    pub x: i64,
    /// 縦の位置 (1/[`GRID`] 画素)。
    pub y: i64,
    /// 丸める前の位置。
    pub place: [f32; 2],
    /// 色。
    pub color: Channels<u8>,
    /// 混ぜる前に足す色 (アルファは使わない)。
    pub glow: Channels<u8>,
    /// テクスチャの座標。
    pub uv: [f32; 2],
}

/// 画素の元の色。
#[derive(Clone, Debug, Save)]
pub enum Shade {
    /// 頂点の色を三頂点の平面で補間したもの。
    Diffuse,
    /// 一つの色。
    Flat(Channels<u8>),
    /// テクスチャの標本に頂点の色を掛けたもの。
    Texture {
        /// 標本するテクスチャ。
        sheet: Sheet,
        /// 標本に掛ける頂点の色。
        dye: Dye,
    },
}

/// テクスチャの標本に掛ける、どの頂点も同じ頂点の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Dye {
    /// 掛ける値 (掛けないなら 255、テクスチャの値を使わないなら 0)。
    pub tint: Channels<u8>,
    /// 掛けた後に足す値 (足さないなら 0)。
    pub glow: Channels<u8>,
}

impl Dye {
    /// 標本 `sample` に掛けた色 (1 が全て)。
    ///
    /// # 契約
    /// - 後: 四つの値とも、掛けてから足して 1 で止めた値 @test(sake::guests d3d9alpha::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9shade::the_default_host_matches_windows)
    fn on(self, [blue, green, red, alpha]: Channels<f32>) -> Channels<f32> {
        let [tint_blue, tint_green, tint_red, _] = shares(self.tint);
        let [glow_blue, glow_green, glow_red, _] = shares(self.glow);
        let lit = |value: f32, tint: f32, glow: f32| (value * tint + glow).min(1.0);
        [lit(blue, tint_blue, glow_blue), lit(green, tint_green, glow_green), lit(red, tint_red, glow_red), self.opacity(alpha)]
    }

    /// 標本のアルファ `alpha` (1 が全て) から求めるアルファ。
    ///
    /// # 契約
    /// - 後: 掛ける値と足す値のアルファを、掛けてから足して 1 で止めた値 @test(tested_texels_match_the_single_precision_alphas) @test(sake::guests d3d9alpha::the_default_host_matches_windows) @test(sake::guests d3d9pal::the_default_host_matches_windows)
    fn opacity(self, alpha: f32) -> f32 {
        let ([_, _, _, kept], [_, _, _, own]) = (self.tint, self.glow);
        (alpha * share(kept) + share(own)).min(1.0)
    }

    /// 四つ目のバイトを使わないテクセルに掛ける値。
    ///
    /// # 契約
    /// - 後: アルファはどのテクセルでも、255 のテクセルの値 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    const fn opaque(self) -> Self {
        let ([tint_blue, tint_green, tint_red, kept], [glow_blue, glow_green, glow_red, own]) = (self.tint, self.glow);
        Dye { tint: [tint_blue, tint_green, tint_red, 0], glow: [glow_blue, glow_green, glow_red, kept.saturating_add(own)] }
    }
}

impl Triangle {
    /// 範囲 `clip` の中の、覆う画素の数。
    ///
    /// # 契約
    /// - 前: `clip` は面の中なので、右と下は 16 ビットに収まる @caller
    /// - 後: [`Canvas::paint`] が下限のアルファ無しで描く画素の数 @test(sake::guests d3d9query::the_default_host_matches_windows) @test(counted_pixels_are_the_painted_ones)
    #[flux_rs::spec(fn(&Self, Rect<u32>) -> u64)]
    #[must_use]
    pub fn pixels(&self, clip: Rect<u32>) -> u64 {
        let Rect { left, top, right, bottom } = clip;
        let mut count = 0u64;
        for piece in pieces::pieces(self) {
            let rows = piece.outline().rows(i64::from(bottom));
            for y in rows.start.max(i64::from(top))..rows.end {
                let span = piece.outline().span(y, i64::from(right));
                count = count.saturating_add(span.end.saturating_sub(span.start.max(i64::from(left))).max(0).unsigned_abs());
            }
        }
        count
    }
}

mod columns;
mod dot;
mod mesh;
#[cfg(test)]
mod recorded;
mod trace;
mod pieces;
mod whole;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::pieces::Spot;
    use super::{Blend, Channels, Dye, Piece, blended, enough, passing, shares, whole};

    /// 端数の無いテクセルの整数の計算は、単精度の計算と同じ値。
    #[test]
    fn whole_texels_match_the_single_precision_colors() {
        let every: Vec<u8> = (0..=u8::MAX).collect();
        for blend in [Blend::Replace, Blend::Sum, Blend::Over, Blend::Glow, Blend::Veil] {
            for alpha in every.iter().copied() {
                for (index, value) in every.iter().copied().enumerate().skip(usize::from(alpha % 5)).step_by(5) {
                    // テクスチャのアルファだけ・頂点のアルファだけ・和・積。
                    let (kept, own) = [(u8::MAX, 0), (0, alpha), (u8::MAX, value.rotate_left(5)), (value.rotate_left(3), 0)].get(index % 4).copied().unwrap_or_default();
                    let glow: Channels<u8> = [0, alpha.rotate_left(3), value.reverse_bits(), own];
                    // 三つに二つは色を掛ける。
                    let tint = if index % 3 == 0 { [u8::MAX, u8::MAX, u8::MAX, kept] } else { [value.rotate_left(1), !alpha, u8::MAX, kept] };
                    let dye = Dye { tint, glow };
                    let texel = [value, value, value, alpha];
                    for low in (value % 7..=u8::MAX).step_by(7) {
                        let under = [low, low.reverse_bits(), !low, alpha];
                        let [blue, green, red, _] = blended(dye.on(shares(texel)), blend, under);
                        let mut pixels = [under; 2];
                        whole::row(dye, blend, false, &[texel], &mut pixels);
                        assert_eq!(pixels, [[blue, green, red, 0], under], "{dye:?} {texel:?} {blend:?} {under:?}");
                        // アルファのある面は、先に 8 ビットへ丸めた色を混ぜる。
                        let mut pixels = [under];
                        whole::row(dye, blend, true, &[texel; 2], &mut pixels);
                        assert_eq!(pixels, [whole::layered(blended(dye.on(shares(texel)), Blend::Replace, under), blend, under)], "{dye:?} {texel:?} {blend:?} {under:?}");
                    }
                }
            }
        }
    }

    /// アルファの試験をする並びは、丸める前のアルファの足りる画素だけを、試験の無い並びと同じ値にする。
    #[test]
    fn tested_texels_match_the_single_precision_alphas() {
        let texels: Vec<Channels<u8>> = (0..=u8::MAX).map(|value| [value, value.reverse_bits(), !value, value.rotate_left(5)]).collect();
        let under = [7, 90, 200, 33];
        for seed in 0..=u8::MAX {
            let mixed = [seed, seed.rotate_left(3), !seed, seed.reverse_bits()];
            let [blue, green, red, _] = mixed;
            for (tint, glow) in [(mixed, [0; 4]), ([u8::MAX; 4], [seed, 9, 0, 0]), ([blue, green, red, 0], [blue, green, red, seed]), ([u8::MAX; 4], mixed)] {
                let dye = Dye { tint, glow };
                let floor = seed.rotate_left(1);
                let mut all = vec![under; texels.len()];
                let mut tested = all.clone();
                whole::row(dye, Blend::Over, true, &texels, &mut all);
                whole::tested(dye, Blend::Over, true, &passing(dye, floor), &texels, &mut tested);
                for ((texel, made), all) in texels.iter().zip(tested).zip(all) {
                    let [_, _, _, own] = dye.on(shares(*texel));
                    assert_eq!(made, if enough(own, Some(floor)) { all } else { under }, "{dye:?} {floor} {texel:?}");
                }
            }
        }
    }

    /// アルファのある面の混ぜは、正確な値との差が 1 より小さい。
    #[test]
    fn layered_values_stay_next_to_the_exact_ones() {
        for alpha in 0..=u8::MAX {
            for source in (alpha % 3..=u8::MAX).step_by(3) {
                for under in (source % 5..=u8::MAX).step_by(5) {
                    let [value, below, share] = [source, under, alpha].map(u32::from);
                    let over = value * share + below * (255 - share);
                    assert!((u32::from(whole::layer(source, under, alpha, true)) * 255).abs_diff(over) < 255, "{source} {under} {alpha}");
                    let glow = (value * share + below * 255).min(255 * 255);
                    assert!((u32::from(whole::layer(source, under, alpha, false)) * 255).abs_diff(glow) < 255, "{source} {under} {alpha}");
                }
            }
        }
    }

    /// 位置 (`x`, `y`) (1/256 画素) の頂点。
    fn spot((x, y): (i64, i64)) -> Spot {
        Spot { at: [x, y], place: [0.0; 2], color: [0.0; 4], uv: [0.0; 2] }
    }

    /// 四角形を二通りの対角線で分けた三角形の組は、どちらも同じ画素を一度ずつ覆う。
    #[test]
    fn neighbours_share_every_pixel_exactly_once() {
        let places = [-300i64, -128, 0, 77, 128, 256, 640, 1000, 1280];
        let mut covered = 0usize;
        for (index, left) in places.iter().enumerate() {
            for right in places.iter().skip(index + 1) {
                for lean in [-200i64, 0, 131, 256] {
                    let quad = [(*left, 64), (*right + lean, 64 - lean), (*right, 1100), (*left - lean, 900)].map(spot);
                    let [a, b, c, d] = quad;
                    let count = |pair: [[Spot; 3]; 2], x: i64, y: i64| {
                        pair.iter().filter_map(|[a, b, c]| Piece::new(*a, *b, *c)).filter(|triangle| triangle.outline().rows(6).contains(&y) && triangle.outline().span(y, 6).contains(&x)).count()
                    };
                    // 行の覆う画素は、三角形の列の中にある。
                    for triangle in [[a, b, c], [a, c, d], [a, b, d], [b, c, d]].into_iter().filter_map(|[a, b, c]| Piece::new(a, b, c)) {
                        let columns = triangle.outline().columns(6);
                        assert!((0..6).all(|y| triangle.outline().span(y, 6).all(|x| columns.contains(&x))), "{triangle:?}");
                    }
                    for y in 0..6 {
                        for x in 0..6 {
                            let (one, other) = (count([[a, b, c], [a, c, d]], x, y), count([[a, b, d], [b, c, d]], x, y));
                            assert!(one <= 1, "({x}, {y}) を二度描く");
                            assert_eq!(one, other, "({x}, {y})");
                            covered += one;
                        }
                    }
                }
            }
        }
        assert!(covered > 100);
    }
}
