//! 線形グラデーションの色の表と、画素から表への歩き。
//!
//! 色の並びを 0 から 1 の整った並びに直し、線の長さから決めた 2 の冪の数の色の表にして、隣の二色を 256 段の重みで混ぜる
//! (guest/d2dpaint.golden の gradient の行の全ての画素で確かめた)。

use crate::color::Route;
use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::blend::{byte, faded, scaled, share};
use super::brush::Look;
use super::form::count;
use super::image::Pixel;
use super::matrix::product;
use super::paint::{Canvas, Placed};
use super::picture::{Walk, between};
use crate::Refusal;
use crate::real::Real;
use self::even::{Even, pixel};
use self::axis::{axis, coefficients, slope};

mod even;
mod axis;
mod radial;
mod table;
pub use even::{half_up};
pub use axis::{table_length};
pub use radial::{Circle, Radial};
pub use table::{weighted_sum, split, Table, table_place};

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;

/// 位置を同じと見る差。
pub(super) const NEAR: Real = Real::from_bits(0x35A0_0000);

/// 色の表の長さの限り。
pub(super) const LONGEST: u32 = 1024;

/// 光の強さを明るさに直す表の最後の段。
pub(super) const LAST_STEP: Real = Real::of(3354.0);

/// 重みの段の数。
pub(super) const WEIGHTS: Real = Real::of(256.0);

/// 32 ビットの符号付きの数に入らない初めの大きさ。
pub(super) const OVERFLOW: Real = Real::of(2_147_483_648.0);

/// 縦の歩きを数え直す行の数。
pub(super) const BAND: u32 = 8;

/// 端の色を続ける (D2D1_EXTEND_MODE_CLAMP)。
pub(super) const CLAMP: u32 = 0;

/// 繰り返す (D2D1_EXTEND_MODE_WRAP)。
pub(super) const WRAP: u32 = 1;

/// 赤、緑、青、透け。
pub(super) type Color = [Real; 4];

/// 色の並びの一つの色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    /// 位置。
    pub at: Real,
    /// 色。
    pub color: Color,
}

/// 画素から表の位置への歩き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Path {
    /// どこでも表の初めの色。
    Still,
    /// 横だけに変わる。
    Across(Walk),
    /// 縦だけに変わる: 初めの行と、行ごとの 24.8 の位置。
    Down(u32, Vec<i32>),
    /// 画素ごとに計算する: 横の係数、縦の係数、原点の値。
    Slope([Real; 3]),
    /// 画素ごとに、進みの積を丸めずに計算する: 横と縦の係数、原点の値。
    Joined([Real; 3]),
    /// 円形: 画素ごとの中心か焦点からの割合。どこでも一色なら無し。
    Radial(Option<radial::Rings>),
}

/// 色の混ぜ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mix {
    /// 渡した値のまま混ぜ、混ぜた色を `route` で変換してから透けを掛ける。変換しないものが D2D1_GAMMA_2_2。
    Encoded(Route),
    /// 光の強さに直して混ぜる (D2D1_GAMMA_1_0)。
    Linear,
    /// 透けを掛けてから混ぜる (D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED)。`route` は透けを外した色に掛ける。
    Premultiplied(Route),
}

/// 線形グラデーションのブラシの値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gradient {
    /// 色の並び。
    pub stops: Vec<Stop>,
    /// 色の混ぜ方。
    pub mix: Mix,
    /// 範囲の外の塗り方 (D2D1_EXTEND_MODE)。
    pub extend: u32,
    /// 色の変わる向きの始めの点。
    pub start: [Real; 2],
    /// 終わりの点。
    pub end: [Real; 2],
}

/// 塗る形の範囲と、縁が横と縦の向きの長方形か。
#[derive(Clone, Copy, Debug)]
pub(super) struct Extent {
    upright: bool,
    origin: [u32; 2],
    end: [u32; 2],
}

/// 線形グラデーション。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Ramp {
    /// 色の表。
    texels: Vec<Pixel>,
    /// 色の表の色の数。
    length: u32,
    /// 範囲の外の塗り方 (D2D1_EXTEND_MODE)。
    extend: u32,
    /// 濃さ。
    opacity: Real,
    /// 縁が横と縦の向きの長方形に塗るか。そうでなければ、重みと混ぜた色の端数を切り捨てる。
    upright: bool,
    /// 歩き。
    path: Path,
}

/// 二つの色を、割合 `share` で混ぜた色。
///
/// # 契約
/// - 後: `first` の (1 - `share`) 倍と `second` の `share` 倍の和 @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(super) fn mixed([a, b, c, d]: Color, [e, f, g, h]: Color, share: Real) -> Color {
    let mix = |from: Real, to: Real| (Real::ONE - share) * from + share * to;
    [mix(a, e), mix(b, f), mix(c, g), mix(d, h)]
}

/// 二つの色 `first` と `second` の間の、位置 `at` の色。
///
/// # 契約
/// - 後: 位置の割合で混ぜた色 @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(super) fn between_stops(first: &Stop, second: &Stop, at: Real) -> Color {
    mixed(first.color, second.color, (at - first.at) / (second.at - first.at))
}

/// 位置 `a` と `b` が同じか。
///
/// # 契約
/// - 後: `b` に対する差の割合 (`b` が 0 なら差) が [`NEAR`] より小さければ `true` @kani(d2d_near_positions)
#[must_use]
pub fn near(a: Real, b: Real) -> bool {
    ((a - b) / if b.is_zero() { Real::ONE } else { b }).abs().below(NEAR)
}

/// 点 `a` と `b` の距離。
///
/// # 契約
/// - 後: 差の二乗の和の平方根 @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(super) fn distance([ax, ay]: [Real; 2], [bx, by]: [Real; 2]) -> Real {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).root()
}

impl Ramp {
    /// 色の並び `stops` (混ぜ方と外の塗り方) と線 `line` (始めと終わり) のブラシで、`canvas` の `placed` を塗る色。
    ///
    /// # 契約
    /// - 拒む: 位置の NaN は `GradientPosition`、固定小数点で歩けない位置は `WideSampling`、作れない並びは `GradientPosition`
    /// - 後: 色の表と歩き。線の長さが無ければ一色で、端の色を続けるなら前と後の色の真ん中、他は並びの全ての平均 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    pub fn new(gradient: Gradient, look: &Look, (canvas, placed): (&Canvas, &Placed)) -> Result<Ramp, Refusal> {
        let extent = Extent { upright: placed.upright(), origin: placed.origin, end: placed.end };
        Ramp::over(gradient, look, canvas, extent)
    }

    /// 画素ごとに違う重みで混ぜる、範囲 `area` の字の色。[`Ramp::new`] の斜めの塗りと同じ色の表と位置。
    ///
    /// # 契約
    /// - 拒む: [`Ramp::new`] の拒むもの
    /// - 後: 画素ごとに表の位置を切り捨てて求める色 @test(sake::guests d2dgradtext::the_default_host_matches_windows)
    pub fn spread(gradient: Gradient, look: &Look, canvas: &Canvas) -> Result<Ramp, Refusal> {
        let extent = Extent { upright: false, origin: [canvas.area.left, canvas.area.top], end: [canvas.area.right, canvas.area.bottom] };
        Ramp::over(gradient, look, canvas, extent)
    }

    /// 画素 (`x`, `y`) の、8 ビットに丸めない色 (青・緑・赤・透けを 256 倍した値)。ブラシの濃さは掛けない。
    ///
    /// # 契約
    /// - 後: 隣の二色を 256 段の重みで混ぜた色 @test(sake::guests d2dgradtext::the_default_host_matches_windows)
    #[must_use]
    pub fn unrounded(&self, at: Point<u32>) -> [u32; 4] {
        let (ends, weight) = self.ends(at.x, at.y);
        weighted_sum(ends.map(|end| end.map(u32::from)), weight)
    }

    fn over(gradient: Gradient, look: &Look, canvas: &Canvas, extent: Extent) -> Result<Ramp, Refusal> {
        let Gradient { stops, mix, extend, start, end } = gradient;
        let even = Even::prepared(stops, mix)?;
        let (opacity, upright) = (share(look.opacity), extent.upright);
        let [[x, y], [far, low]] = [start, end];
        let ends = if x.equals(far) && y.equals(low) { None } else { Some(axis(product(look.matrix, canvas.matrix), start, end)) };
        let found = ends.and_then(|(from, to, length)| {
            let length = table_length(length, extend);
            coefficients(from, to, length, extend).map(|path| (path, length))
        });
        let one = || if extend == CLAMP { vec![pixel(even.middle(), mix)] } else { even.pieces(1, mix) };
        let Some((path, length)) = found else { return Ok(Ramp { texels: one(), length: 1, extend, opacity, upright, path: Path::Still }) };
        let texels = match (extend, length.checked_sub(2)) {
            (CLAMP, None) => one(),
            (CLAMP, Some(inner)) => core::iter::once(pixel(even.before, mix)).chain(even.pieces(inner, mix)).chain([pixel(even.after, mix)]).collect(),
            (_, _) => even.pieces(length, mix),
        };
        Ok(Ramp { texels, length, extend, opacity, upright, path: Path::new(path, (length, extend), extent)? })
    }

    /// 表の `at` 番目の色。外は [`Ramp`] の外の塗り方で決まる色。
    ///
    /// # 契約
    /// - 後: 端の色を続けるなら近い端、繰り返すなら余りの、折り返すなら二周で戻る番号の色 @kani(d2d_ramp_places) @test(sake::guests d2dpaint::the_default_host_matches_windows)
    fn texel(&self, at: i32) -> Pixel {
        self.texels.get(sake_mem::guest::host_len(table_place(at, Table { length: self.length, extend: self.extend }))).copied().absent(Absent::PastEnd, [0; 4])
    }

    /// 色の表の位置 `place` の、色の番号と重み。
    ///
    /// # 契約
    /// - 後: 整数の部分と、256 段の重み。縁が横と縦の向きの長方形なら最も近い重み、他は切り捨てた重み @test(sake::guests d2dshape::the_default_host_matches_windows)
    fn placed(&self, place: Real) -> (i32, u8) {
        let whole = place.floored();
        let bias = if self.upright { Real::HALF } else { Real::ZERO };
        split(whole.wrapping_mul(256).wrapping_add(((place - Real::from_int(whole)) * WEIGHTS + bias).floored()))
    }

    /// 画素 (`x`, `y`) の色。
    ///
    /// # 契約
    /// - 後: 隣の二色を 256 段の重みで混ぜ、濃さを掛けた色。縁が横と縦の向きの長方形の他は、重みと混ぜた色の端数を切り捨てる @test(sake::guests d2dpaint::the_default_host_matches_windows) @test(sake::guests d2dshape::the_default_host_matches_windows)
    #[must_use]
    pub fn at(&self, at: Point<u32>) -> Pixel {
        let Point { x, y } = at;
        let (ends, weight) = self.ends(x, y);
        if self.upright {
            let [first, second] = ends;
            return scaled(between(first, second, weight), byte(self.opacity));
        }
        faded(weighted_sum(ends.map(|end| end.map(u32::from)), weight), self.opacity)
    }

    /// 画素 (`x`, `y`) の色を混ぜる隣の二色と重み。
    ///
    /// # 契約
    /// - 後: 歩きの位置の二色と 256 段の重み @test(sake::guests d2dpaint::the_default_host_matches_windows)
    fn ends(&self, x: u32, y: u32) -> ([Pixel; 2], u8) {
        let (at, weight) = match &self.path {
            Path::Still | Path::Radial(None) => (0, 0),
            Path::Radial(Some(rings)) => rings.place([x, y], Table { length: self.length, extend: self.extend }),
            Path::Across(walk) => walk.weighted(x),
            Path::Down(top, rows) => split(rows.get(sake_mem::guest::host_len(y.wrapping_sub(*top))).copied().absent(Absent::PastEnd, 0)),
            Path::Slope(path) => self.placed(slope(*path, [x, y], count(self.length))),
            Path::Joined([across, down, origin]) => {
                let (step, at) = if across.is_zero() { (*down, y) } else { (*across, x) };
                self.placed(step.times_plus(count(at) + Real::HALF, *origin) * count(self.length) - Real::HALF)
            }
        };
        ([self.texel(at), self.texel(at.wrapping_add(1))], weight)
    }
}
