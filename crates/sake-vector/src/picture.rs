//! ビットマップの画素の引き方。横と縦を 16.16 の固定小数点で歩く (guest/d2dpaint.golden の bitmap.* の行の全ての画素で確かめた)。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::blend::{byte, faded, scaled, share};
use super::cover::{Edges, moved};
use super::form::count;
use super::image::Pixel;
use super::matrix::{Matrix, inverse, product};
use super::paint::{Canvas, Placed};
use super::ramp::weighted_sum;
use crate::Refusal;
use crate::real::{Double, Real};

mod brush;
mod coverage;
mod extend;
mod walk;
pub use extend::Extend;
pub use walk::{Walk, between, Drawing};

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;

/// 16.16 の 1。
pub(super) const UNIT: Real = Real::of(65536.0);

/// 32 ビットの符号付きの数に入らない初めの大きさ。
pub(super) const OVERFLOW: Real = Real::of(2_147_483_648.0);

/// 引き方の決まったビットマップ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Picture {
    /// 描く頼み。
    drawing: Drawing,
    /// 描く先の画素から位置への歩き。
    route: Route,
}

/// 描く先の画素から、ビットマップの位置への歩き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
    /// 画素ごとに、描く先の画素からビットマップの画素へ移す。
    Slanted {
        /// 移し方。
        slant: Slant,
        /// 混ぜるとき、横の二つを先に混ぜるか (ブラシの変換が横と縦を混ぜる)。
        rows: bool,
    },
}

/// 斜めの行列で描く先の画素からビットマップの位置へ戻る計算と、重みの丸め方。ビットマップの画素の数で変わる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Slant {
    /// 幅が 2 の累乗: 単精度の逆の行列。横の重みは切り捨て、縦の重みは高さも 2 の累乗のとき (`tall`) だけ切り捨てる。
    Single {
        /// 描く先の画素からビットマップの画素への行列。
        back: Matrix,
        /// 高さが 2 の累乗か。
        tall: bool,
    },
    /// 他の幅: 置く方の行列を倍精度で解く。重みは最も近い段へ丸める。
    Double(Matrix),
}

impl Slant {
    /// 描く先の画素 `place` の、ビットマップの上の位置。
    ///
    /// # 契約
    /// - 後: 画素の真ん中を逆に移した位置 @test(sake::guests d2dedge::the_default_host_matches_windows)
    fn position(&self, place: [u32; 2]) -> [Double; 2] {
        let place = place.map(|at| count(at) + Real::HALF);
        match self {
            Slant::Single { back, .. } => moved(*back, place).map(Double::of),
            Slant::Double(ahead) => {
                let ([a, b, c, d, dx, dy], [x, y]) = (ahead.map(Double::of), place.map(Double::of));
                let (scale, x, y) = (a * d - b * c, x - dx, y - dy);
                [(d * x - c * y) / scale, (-b * x + a * y) / scale]
            }
        }
    }

    /// 横と縦の重みに足して丸める数。
    ///
    /// # 契約
    /// - 後: 切り捨てる向きは 0、最も近い段へ丸める向きは 1/2 @test(sake::guests d2dedge::the_default_host_matches_windows)
    const fn rounding(&self) -> [Double; 2] {
        let (zero, half) = (Double::ZERO, Double::exact(0.5));
        match self {
            Slant::Single { tall: true, .. } => [zero; 2],
            Slant::Single { tall: false, .. } => [zero, half],
            Slant::Double(_) => [half; 2],
        }
    }
}

/// 長さ `extent` (1/96 インチ)、画素の数 `pixels` の向きで、`first` から `second` までを引く範囲。
///
/// # 契約
/// - 拒む: NaN か、同じ無限大どうしか、幅が無ければ `None`
/// - 後: 順に並べて、はみ出した側だけを端に寄せた範囲。`extent` の外側だけなら逆さまの範囲 @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn cut(first: Real, second: Real, extent: Real) -> Option<(Real, Real)> {
    if !(first.at_most(second) || second.at_most(first)) || (first.equals(second) && !first.is_finite()) {
        return None;
    }
    let (low, high) = (first.smaller(second).larger(Real::ZERO), first.larger(second).smaller(extent));
    (!low.equals(high)).then_some((low, high))
}

/// ビットマップを引く範囲。
#[derive(Clone, Copy, Debug)]
pub struct Taken {
    /// 画素での範囲。
    texels: Edges,
    /// 範囲を置く先。
    pub place: Edges,
}

impl Drawing {
    /// `source` の範囲を `place` へ描くときの、引く範囲と置く先。
    ///
    /// # 契約
    /// - 拒む: 描く物が無ければ `None`
    /// - 後: 範囲を渡さなければ全て、置く先を渡さなければ原点からの引く範囲と同じ大きさ。引く範囲か置く先に幅か高さが無いか、置く先が有限でなければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
    pub fn taken(&self, place: Option<Edges>, source: Option<Edges>) -> Option<Taken> {
        let ([wide, tall], [across, down]) = (self.image.pixels().map(count), self.scale);
        let (width, height) = (wide / across, tall / down);
        let [left, top, right, bottom] = match source {
            None => [Real::ZERO, Real::ZERO, width, height],
            Some([left, top, right, bottom]) => {
                let ((left, right), (top, bottom)) = (cut(left, right, width)?, cut(top, bottom, height)?);
                [left, top, right, bottom]
            }
        };
        let [x, y, far, low] = place.absent(Absent::Omitted, [Real::ZERO, Real::ZERO, right - left, bottom - top]);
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
    pub fn picture(self, canvas: &Canvas, placed: &Placed, taken: &Taken) -> Result<Option<Picture>, Refusal> {
        if self.image.format().read_order().is_none() {
            return Err(Refusal::UnpaintedFormat);
        }
        let Some(back) = back(canvas.matrix, taken) else { return Ok(None) };
        let [wide, tall] = self.image.pixels();
        if !placed.upright() {
            let single = Slant::Single { back, tall: tall.is_power_of_two() };
            let slant = if wide.is_power_of_two() { single } else { Slant::Double(ahead(canvas.matrix, taken)) };
            return Ok(Some(Picture { drawing: self, route: Route::Slanted { slant, rows: false } }));
        }
        self.walked(placed, back).map(Some)
    }

    /// 横と縦を混ぜない行列 `back` で戻して、`placed` の横と縦を別々に歩く引き方。
    ///
    /// # 契約
    /// - 拒む: 16.16 で歩けない位置は `WideSampling`
    /// - 後: 画素の中心を戻した位置の歩き。混ぜるときは半画素戻す @test(sake::guests d2dpaint::the_default_host_matches_windows) @test(sake::guests d2dbbrushfill::the_default_host_matches_windows)
    fn walked(self, placed: &Placed, back: Matrix) -> Result<Picture, Refusal> {
        let ([xu, xv, yu, yv, u, v], [wide, tall]) = (back, self.image.pixels().map(count));
        let turned = !(xv.is_zero() && yu.is_zero());
        let ([left, top], [right, bottom]) = (placed.origin, placed.end);
        let centre = if self.linear { Real::HALF } else { Real::ZERO };
        let walk = |span: [u32; 2], step: Real, offset: Real, size: Real| Walk::new(span, step / size * size, offset / size * size - centre);
        let (across, down) = if turned {
            (walk([left, right], xv, v, tall)?, walk([top, bottom], yu, u, wide)?)
        } else {
            (walk([left, right], xu, u, wide)?, walk([top, bottom], yv, v, tall)?)
        };
        Ok(Picture { drawing: self, route: Route::Upright { across, down, turned } })
    }
}

/// `taken` の置く先を行列 `matrix` で移した画素から、ビットマップの画素への行列。
///
/// # 契約
/// - 拒む: 逆の行列が無ければ `None`
/// - 後: 置く方の行列の逆。`matrix` が単位行列なら、二つの範囲から直に計算した行列 @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn back(matrix: Matrix, taken: &Taken) -> Option<Matrix> {
    let ([left, top, right, bottom], [x, y, far, low]) = (taken.texels, taken.place);
    let (zero, one) = (Real::ZERO, Real::ONE);
    if matrix.iter().zip([one, zero, zero, one, zero, zero]).all(|(held, plain)| held.equals(plain)) {
        let (across, down) = ((right - left) / (far - x), (bottom - top) / (low - y));
        return Some([across, zero, zero, down, left - x * across, top - y * down]);
    }
    inverse(ahead(matrix, taken))
}

/// ビットマップの画素を、`taken` の置く先へ伸ばして行列 `matrix` で移す行列。
///
/// # 契約
/// - 後: 引く範囲を置く先へ伸ばす行列と `matrix` の積 @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn ahead(matrix: Matrix, taken: &Taken) -> Matrix {
    let ([left, top, right, bottom], [x, y, far, low]) = (taken.texels, taken.place);
    let (across, down) = ((far - x) / (right - left), (low - y) / (bottom - top));
    product([across, Real::ZERO, Real::ZERO, down, x - left * across, y - top * down], matrix)
}

impl Picture {
    /// ビットマップの画素 (`x`, `y`)。外は塗り方の決める画素。
    ///
    /// # 契約
    /// - 後: [`Extend::index`] の画素の色。画素が無ければ透けた黒 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    fn texel(&self, x: i32, y: i32) -> Pixel {
        let [width, height] = self.drawing.image.pixels();
        let [across, down] = self.drawing.extend;
        let [blue, green, red, alpha] = self.drawing.image.color(Point { x: across.index(x, width), y: down.index(y, height) }).absent(Absent::PastEnd, [0; 4]);
        [blue, green, red, if self.drawing.opaque { 255 } else { alpha }]
    }

    /// 描く先の画素 `place` を `slant` で移した位置の色。
    ///
    /// # 契約
    /// - 後: 混ぜるなら、`rows` なら最も近い段へ丸めた重みで横に混ぜた二つを縦に 1/256 で丸めながら混ぜ、他は [`Slant::rounding`] で丸めた重みで縦に混ぜた二つを 7 ビット多く持ったまま横に混ぜ、濃さを掛けた色 @test(sake::guests d2dshape::the_default_host_matches_windows) @test(sake::guests d2dedge::the_default_host_matches_windows)
    fn slanted(&self, (slant, rows): (Slant, bool), place: [u32; 2]) -> Pixel {
        // 横から混ぜるときは、どの大きさでも最も近い段へ丸める。
        let ([across, down], [first, second]) = (slant.position(place), if rows { [Double::exact(0.5); 2] } else { slant.rounding() });
        let opacity = share(self.drawing.opacity);
        let whole = |at: Double| at.floored().real().floored();
        if !self.drawing.linear {
            return faded(self.texel(whole(across), whole(down)).map(|value| u32::from(value) << 8), opacity);
        }
        let split = |at: Double, rounding: Double| {
            let at = at - Double::exact(0.5);
            let part = whole((at - at.floored()) * Double::exact(256.0) + rounding);
            let [weight, ..] = part.to_le_bytes();
            (whole(at).wrapping_add(part >> 8), weight)
        };
        let ((x, along), (y, below)) = (split(across, first), split(down, second));
        if rows {
            let row = |y: i32| between(self.texel(x, y), self.texel(x.wrapping_add(1), y), along);
            return scaled(between(row(y), row(y.wrapping_add(1)), below), byte(opacity));
        }
        let pair = |x: i32| weighted_sum([self.texel(x, y), self.texel(x, y.wrapping_add(1))].map(|texel| texel.map(u32::from)), below).map(|value| value >> 1);
        faded(weighted_sum([pair(x), pair(x.wrapping_add(1))], along).map(|value| value >> 7), opacity)
    }

    /// 描く先の画素 (`x`, `y`) の色。
    ///
    /// # 契約
    /// - 後: 引いた色に濃さを掛けた色。混ぜるなら、向きを保つ行列は縦から、入れ替える行列は横から混ぜ、斜めの行列は [`Picture::slanted`] @test(sake::guests d2dpaint::the_default_host_matches_windows)
    #[must_use]
    pub fn at(&self, at: Point<u32>) -> Pixel {
        let Point { x, y } = at;
        let (column, row, turned) = match &self.route {
            Route::Upright { across, down, turned } => (across, down, *turned),
            Route::Slanted { slant, rows } => return self.slanted((*slant, *rows), [x, y]),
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
