//! ビットマップの画素の引き方。横と縦を 16.16 の固定小数点で歩く (guest/d2dpaint.golden の bitmap.* の行の全ての画素で確かめた)。

use super::blend::{byte, faded, scaled, share};
use super::cover::{Edges, moved};
use super::form::count;
use super::image::{Image, Pixel};
use super::matrix::{Matrix, inverse, product};
use super::paint::{Canvas, Placed};
use super::ramp::weighted_sum;
use crate::win::cases::D2d1Case;
use crate::win::real::Real;

#[cfg(kani)]
mod proofs;

/// 16.16 の 1。
const UNIT: Real = Real::of(65536.0);
/// 32 ビットの符号付きの数に入らない初めの大きさ。
const OVERFLOW: Real = Real::of(2_147_483_648.0);

/// 一方の向きの、画素から位置への歩き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Walk {
    /// 初めの画素の位置 (16.16)。
    start: i32,
    /// 一画素の進み (16.16)。
    step: i32,
    /// 初めの画素。
    first: u32,
}

impl Walk {
    /// 画素 `first` の真ん中から `end` の前まで、一画素に `step` 進み、0 の位置が `offset` の歩き。
    ///
    /// # 契約
    /// - 拒む: 位置か進みが 16.16 に入らなければ `WideSampling`
    /// - 後: 初めの位置と進みを、それぞれ最も近い 16.16 にした歩き @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (入らなければ断る)
    #[flux_rs::spec(fn([u32; 2], Real, Real) -> Result<Walk, D2d1Case>)]
    pub(super) fn new([first, end]: [u32; 2], step: Real, offset: Real) -> Result<Walk, D2d1Case> {
        let fixed = |value: Real| {
            let value = value * UNIT;
            if value.abs().below(OVERFLOW) { Ok(value.nearest()) } else { Err(D2d1Case::WideSampling) }
        };
        let walk = Walk { start: fixed(step * (count(first) + Real::HALF) + offset)?, step: fixed(step)?, first };
        let last = i64::from(walk.step).wrapping_mul(i64::from(end.saturating_sub(first))).wrapping_add(i64::from(walk.start));
        i32::try_from(last).map_or(Err(D2d1Case::WideSampling), |_| Ok(walk))
    }

    /// 画素 `at` の位置 (16.16)。
    ///
    /// # 契約
    /// - 後: 初めの位置に、進んだ画素の数だけ進みを足した位置 @kani(d2d_walks)
    ///
    /// 篩型で絞らない: 位置はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&Self, u32) -> i32)]
    const fn position(&self, at: u32) -> i32 {
        self.start.wrapping_add(self.step.wrapping_mul(at.wrapping_sub(self.first).cast_signed()))
    }

    /// 画素 `at` の位置の、整数と 256 段の重み。
    ///
    /// # 契約
    /// - 後: 24.8 に丸めた位置の、整数の部分と小数の部分 @kani(d2d_walks) @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, u32) -> (i32, u8))]
    pub(super) const fn weighted(&self, at: u32) -> (i32, u8) {
        let place = self.position(at).wrapping_add(128) >> 8;
        let [weight, ..] = place.to_le_bytes();
        (place >> 8, weight)
    }
}

/// 二つの画素 `a` と `b` を、重み `weight` / 256 で混ぜた画素。
///
/// # 契約
/// - 後: バイトごとに丸めた重み付きの平均。どのバイトも二つの間 @kani(d2d_weighted_bytes) @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも
#[flux_rs::spec(fn([u8; 4], [u8; 4], u8) -> [u8; 4])]
pub(super) fn between([a, b, c, d]: Pixel, [e, f, g, h]: Pixel, weight: u8) -> Pixel {
    let mixed = |from: u8, to: u8| {
        let whole = u32::from(from).wrapping_mul(256_u32.wrapping_sub(u32::from(weight))).wrapping_add(u32::from(to).wrapping_mul(u32::from(weight)));
        let [_, value, ..] = whole.wrapping_add(128).to_le_bytes();
        value
    };
    [mixed(a, e), mixed(b, f), mixed(c, g), mixed(d, h)]
}

/// ビットマップを描く頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Drawing {
    /// 引く画素。
    pub(super) image: Image,
    /// 1/96 インチあたりの画素の数。
    pub(super) scale: [Real; 2],
    /// 濃さ。
    pub(super) opacity: Real,
    /// 周りの画素と混ぜるか。
    pub(super) linear: bool,
    /// 透けを見ないか。
    pub(super) opaque: bool,
}

/// 引き方の決まったビットマップ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Picture {
    /// 描く頼み。
    drawing: Drawing,
    /// 描く先の画素から位置への歩き。
    route: Route,
}

/// 描く先の画素から、ビットマップの位置への歩き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    /// 横と縦を別々に歩く。
    Upright {
        /// 描く先の横の歩き。
        across: Walk,
        /// 描く先の縦の歩き。
        down: Walk,
        /// 描く先の横が、ビットマップの縦か。
        turned: bool,
    },
    /// 画素ごとに、描く先の画素からビットマップの画素への行列で移す。
    Slanted(Matrix),
}

/// 長さ `extent` (1/96 インチ)、画素の数 `pixels` の向きで、`first` から `second` までを引く範囲。
///
/// # 契約
/// - 拒む: NaN か、同じ無限大どうしか、幅が無ければ `None`
/// - 後: 順に並べて、はみ出した側だけを端に寄せた範囲。`extent` の外側だけなら逆さまの範囲 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも
#[flux_rs::spec(fn(Real, Real, Real) -> Option<(Real, Real)>)]
fn cut(first: Real, second: Real, extent: Real) -> Option<(Real, Real)> {
    if !(first.at_most(second) || second.at_most(first)) || (first.equals(second) && !first.is_finite()) {
        return None;
    }
    let (low, high) = (first.smaller(second).larger(Real::ZERO), first.larger(second).smaller(extent));
    (!low.equals(high)).then_some((low, high))
}

/// ビットマップを引く範囲。
#[derive(Clone, Copy, Debug)]
pub(super) struct Taken {
    /// 画素での範囲。
    texels: Edges,
    /// 範囲を置く先。
    pub(super) place: Edges,
}

impl Drawing {
    /// `source` の範囲を `place` へ描くときの、引く範囲と置く先。
    ///
    /// # 契約
    /// - 拒む: 描く物が無ければ `None`
    /// - 後: 範囲を渡さなければ全て、置く先を渡さなければ原点からの引く範囲と同じ大きさ。引く範囲か置く先に幅か高さが無いか、置く先が有限でなければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[flux_rs::spec(fn(&Self, Option<[Real; 4]>, Option<[Real; 4]>) -> Option<Taken>)]
    pub(super) fn taken(&self, place: Option<Edges>, source: Option<Edges>) -> Option<Taken> {
        let ([wide, tall], [across, down]) = (self.image.pixels().map(count), self.scale);
        let (width, height) = (wide / across, tall / down);
        let [left, top, right, bottom] = match source {
            None => [Real::ZERO, Real::ZERO, width, height],
            Some([left, top, right, bottom]) => {
                let ((left, right), (top, bottom)) = (cut(left, right, width)?, cut(top, bottom, height)?);
                [left, top, right, bottom]
            }
        };
        let [x, y, far, low] = place.unwrap_or([Real::ZERO, Real::ZERO, right - left, bottom - top]);
        if ![x, y, far, low].iter().all(|edge| edge.is_finite()) {
            return None;
        }
        let ordered = if place.is_some() { [x.smaller(far), y.smaller(low), x.larger(far), y.larger(low)] } else { [x, y, far, low] };
        let [x, y, far, low] = ordered;
        if far.at_most(x) || low.at_most(y) {
            return None;
        }
        let texel = |value: Real, extent: Real, pixels: Real, scale: Real| if value.equals(extent) { pixels } else { value * scale };
        let texels = if source.is_some() {
            [texel(left, width, wide, across), texel(top, height, tall, down), texel(right, width, wide, across), texel(bottom, height, tall, down)]
        } else {
            [Real::ZERO, Real::ZERO, wide, tall]
        };
        Some(Taken { texels, place: ordered })
    }

    /// 範囲 `taken` を、`canvas` の `placed` へ描くときの引き方。
    ///
    /// # 契約
    /// - 拒む: 16.16 で歩けない位置は `WideSampling`、色を 1 バイトずつ持たない形式は `UnpaintedFormat`
    /// - 後: 置く先から画素への逆の行列を、16.16 の歩きにした引き方。逆の行列が無ければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
    pub(super) fn picture(self, canvas: &Canvas, placed: &Placed, taken: &Taken) -> Result<Option<Picture>, D2d1Case> {
        if self.image.format().order().is_none() {
            return Err(D2d1Case::UnpaintedFormat);
        }
        let Some([xu, xv, yu, yv, u, v]) = back(canvas.matrix, taken) else { return Ok(None) };
        let [wide, tall] = self.image.pixels().map(count);
        if !placed.upright() {
            return Ok(Some(Picture { drawing: self, route: Route::Slanted([xu, xv, yu, yv, u, v]) }));
        }
        let turned = !(xv.is_zero() && yu.is_zero());
        let ([left, top], [right, bottom]) = (placed.origin, placed.end);
        let centre = if self.linear { Real::HALF } else { Real::ZERO };
        let walk = |span: [u32; 2], step: Real, offset: Real, size: Real| Walk::new(span, step / size * size, offset / size * size - centre);
        let (across, down) = if turned {
            (walk([left, right], xv, v, tall)?, walk([top, bottom], yu, u, wide)?)
        } else {
            (walk([left, right], xu, u, wide)?, walk([top, bottom], yv, v, tall)?)
        };
        Ok(Some(Picture { drawing: self, route: Route::Upright { across, down, turned } }))
    }
}

/// `taken` の置く先を行列 `matrix` で移した画素から、ビットマップの画素への行列。
///
/// # 契約
/// - 拒む: 逆の行列が無ければ `None`
/// - 後: 置く方の行列の逆。`matrix` が単位行列なら、二つの範囲から直に計算した行列 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも
#[flux_rs::spec(fn([Real; 6], &Taken) -> Option<[Real; 6]>)]
fn back(matrix: Matrix, taken: &Taken) -> Option<Matrix> {
    let ([left, top, right, bottom], [x, y, far, low]) = (taken.texels, taken.place);
    let (zero, one) = (Real::ZERO, Real::ONE);
    if matrix.iter().zip([one, zero, zero, one, zero, zero]).all(|(held, plain)| held.equals(plain)) {
        let (across, down) = ((right - left) / (far - x), (bottom - top) / (low - y));
        return Some([across, zero, zero, down, left - x * across, top - y * down]);
    }
    let (across, down) = ((far - x) / (right - left), (low - y) / (bottom - top));
    inverse(product([across, zero, zero, down, x - left * across, y - top * down], matrix))
}

impl Picture {
    /// ビットマップの画素 (`x`, `y`)。外は一番近い端の画素。
    ///
    /// # 契約
    /// - 後: 端に寄せた画素の色。画素が無ければ透けた黒 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (端に寄せる)
    #[flux_rs::spec(fn(&Self, i32, i32) -> [u8; 4])]
    fn texel(&self, x: i32, y: i32) -> Pixel {
        let [width, height] = self.drawing.image.pixels();
        let held = |at: i32, size: u32| at.max(0).cast_unsigned().min(size.saturating_sub(1));
        let [blue, green, red, alpha] = self.drawing.image.color(held(x, width), held(y, height)).unwrap_or([0; 4]);
        [blue, green, red, if self.drawing.opaque { 255 } else { alpha }]
    }

    /// 描く先の画素 (`x`, `y`) を行列 `matrix` で移した位置の色。
    ///
    /// # 契約
    /// - 後: 混ぜるなら、端数を切り捨てた重みで縦に混ぜた二つを横に混ぜ、[`faded`] で濃さを掛けた色 @test(sake::guests d2dshape::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は端に寄せる)
    #[flux_rs::spec(fn(&Self, [Real; 6], [u32; 2]) -> [u8; 4])]
    fn slanted(&self, matrix: Matrix, place: [u32; 2]) -> Pixel {
        let place = moved(matrix, place.map(|at| count(at) + Real::HALF));
        let opacity = share(self.drawing.opacity);
        if !self.drawing.linear {
            let [x, y] = place.map(Real::floored);
            return faded(self.texel(x, y).map(|value| u32::from(value) << 8), opacity);
        }
        let [(x, along), (y, below)] = place.map(|at| {
            let (at, whole) = (at - Real::HALF, (at - Real::HALF).floored());
            let [weight, ..] = ((at - Real::from_int(whole)) * Real::of(256.0)).floored().to_le_bytes();
            (whole, weight)
        });
        let pair = |x: i32| weighted_sum([self.texel(x, y), self.texel(x, y.wrapping_add(1))].map(|texel| texel.map(u32::from)), below).map(|value| value >> 1);
        faded(weighted_sum([pair(x), pair(x.wrapping_add(1))], along).map(|value| value >> 7), opacity)
    }

    /// 描く先の画素 (`x`, `y`) の色。
    ///
    /// # 契約
    /// - 後: 引いた色に濃さを掛けた色。混ぜるなら、向きを保つ行列は縦から、入れ替える行列は横から混ぜ、斜めの行列は [`Picture::slanted`] @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, u32, u32) -> [u8; 4])]
    pub(super) fn at(&self, x: u32, y: u32) -> Pixel {
        let (column, row, turned) = match &self.route {
            Route::Upright { across, down, turned } => (across, down, *turned),
            Route::Slanted(matrix) => return self.slanted(*matrix, [x, y]),
        };
        let color = if self.drawing.linear {
            let ((first, first_weight), (second, second_weight)) = (column.weighted(x), row.weighted(y));
            // 描く先の縦に並ぶ二つを先に混ぜ、続けて横を混ぜる。
            let texel = |along: i32, beside: i32| if turned { self.texel(beside, along) } else { self.texel(along, beside) };
            let pair = |along: i32| between(texel(along, second), texel(along, second.wrapping_add(1)), second_weight);
            between(pair(first), pair(first.wrapping_add(1)), first_weight)
        } else {
            let (first, second) = (column.position(x) >> 16, row.position(y) >> 16);
            if turned { self.texel(second, first) } else { self.texel(first, second) }
        };
        scaled(color, byte(share(self.drawing.opacity)))
    }
}
