//! 線形グラデーションの色の表と、画素から表への歩き。
//!
//! 色の並びを 0 から 1 の整った並びに直し、線の長さから決めた 2 の冪の数の色の表にして、隣の二色を 256 段の重みで混ぜる
//! (guest/d2dpaint.golden の gradient の行の全ての画素で確かめた)。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::blend::{byte, faded, part, scaled, share};
use super::brush::Look;
use super::color::{Route, converted};
use super::cover::moved;
use super::form::count;
use super::image::Pixel;
use super::matrix::{Matrix, product};
use super::paint::{Canvas, Placed};
use super::picture::{Walk, between};
use crate::Refusal;
use crate::real::{Real, displayed};

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;

/// 位置を同じと見る差。
const NEAR: Real = Real::from_bits(0x35A0_0000);
/// 色の表の長さの限り。
const LONGEST: u32 = 1024;
/// 光の強さを明るさに直す表の最後の段。
const LAST_STEP: Real = Real::of(3354.0);
/// 重みの段の数。
const WEIGHTS: Real = Real::of(256.0);
/// 32 ビットの符号付きの数に入らない初めの大きさ。
const OVERFLOW: Real = Real::of(2_147_483_648.0);
/// 縦の歩きを数え直す行の数。
const BAND: u32 = 8;
/// 端の色を続ける (D2D1_EXTEND_MODE_CLAMP)。
const CLAMP: u32 = 0;
/// 繰り返す (D2D1_EXTEND_MODE_WRAP)。
const WRAP: u32 = 1;

/// 赤、緑、青、透け。
type Color = [Real; 4];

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
enum Path {
    /// どこでも表の初めの色。
    #[save(1)]
    Still,
    /// 横だけに変わる。
    #[save(2)]
    Across(#[save(1)] Walk),
    /// 縦だけに変わる: 初めの行と、行ごとの 24.8 の位置。
    #[save(3)]
    Down(#[save(1)] u32, #[save(2)] Vec<i32>),
    /// 画素ごとに計算する: 横の係数、縦の係数、原点の値。
    #[save(4)]
    Slope(#[save(1)] [Real; 3]),
    /// 画素ごとに、進みの積を丸めずに計算する: 横と縦の係数、原点の値。
    #[save(5)]
    Joined(#[save(1)] [Real; 3]),
}

/// 線形グラデーションのブラシの値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gradient {
    /// 色の並び。
    pub stops: Vec<Stop>,
    /// 色を混ぜる空間 (D2D1_GAMMA)。
    pub gamma: u32,
    /// 範囲の外の塗り方 (D2D1_EXTEND_MODE)。
    pub extend: u32,
    /// 色の変わる向きの始めの点。
    pub start: [Real; 2],
    /// 終わりの点。
    pub end: [Real; 2],
}

/// 塗る形の範囲と、縁が横と縦の向きの長方形か。
#[derive(Clone, Copy, Debug)]
struct Extent {
    upright: bool,
    origin: [u32; 2],
    end: [u32; 2],
}

/// 線形グラデーション。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Ramp {
    /// 色の表。
    #[save(1)]
    texels: Vec<Pixel>,
    /// 色の表の色の数。
    #[save(2)]
    length: u32,
    /// 範囲の外の塗り方 (D2D1_EXTEND_MODE)。
    #[save(3)]
    extend: u32,
    /// 濃さ。
    #[save(4)]
    opacity: Real,
    /// 縁が横と縦の向きの長方形に塗るか。そうでなければ、重みと混ぜた色の端数を切り捨てる。
    #[save(5)]
    upright: bool,
    /// 歩き。
    #[save(6)]
    path: Path,
}

/// 二つの色を、割合 `share` で混ぜた色。
///
/// # 契約
/// - 後: `first` の (1 - `share`) 倍と `second` の `share` 倍の和 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
fn mixed([a, b, c, d]: Color, [e, f, g, h]: Color, share: Real) -> Color {
    let mix = |from: Real, to: Real| (Real::ONE - share) * from + share * to;
    [mix(a, e), mix(b, f), mix(c, g), mix(d, h)]
}

/// 二つの色 `first` と `second` の間の、位置 `at` の色。
///
/// # 契約
/// - 後: 位置の割合で混ぜた色 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (計算するだけ)
fn between_stops(first: &Stop, second: &Stop, at: Real) -> Color {
    mixed(first.color, second.color, (at - first.at) / (second.at - first.at))
}

/// 位置 `a` と `b` が同じか。
///
/// # 契約
/// - 後: `b` に対する差の割合 (`b` が 0 なら差) が [`NEAR`] より小さければ `true` @kani(d2d_near_positions)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[must_use]
pub fn near(a: Real, b: Real) -> bool {
    ((a - b) / if b.is_zero() { Real::ONE } else { b }).abs().below(NEAR)
}

/// 0 から 1 の整った色の並び。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Even {
    /// 初めの位置が 0、最後の位置が 1 の、位置の順の色。
    stops: Vec<Stop>,
    /// 0 より前の色。
    before: Color,
    /// 1 より後の色。
    after: Color,
}

impl Even {
    /// 頼まれた並び `stops` を、0 から 1 の並びにする。
    ///
    /// # 契約
    /// - 拒む: 並びが無ければ `None`
    /// - 後: 位置の順に並べ、0 と 1 をまたぐ所は混ぜた色で切り、同じ位置の色は初めと最後の二つだけを残す。並びが無ければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (NaN は呼ぶ側が断る)
    fn new(mut stops: Vec<Stop>) -> Option<Even> {
        stops.sort_by(|a, b| if a.at.below(b.at) { core::cmp::Ordering::Less } else if b.at.below(a.at) { core::cmp::Ordering::Greater } else { core::cmp::Ordering::Equal });
        let (zero, one) = (Real::ZERO, Real::ONE);
        let (first, last) = (*stops.first()?, *stops.last()?);
        let inside = stops.iter().position(|stop| near(stop.at, zero) || !stop.at.below(zero));
        let mut held: Vec<Stop> = Vec::new();
        let (before, rest) = match inside {
            None => (last.color, stops.len()),
            Some(at) => {
                let found = stops.get(at)?;
                if near(found.at, zero) {
                    let same = stops.iter().skip(at).take_while(|stop| near(stop.at, zero)).count();
                    let next = at.saturating_add(same);
                    held.push(Stop { at: zero, color: stops.get(next.saturating_sub(1))?.color });
                    (found.color, next)
                } else if let Some(previous) = at.checked_sub(1).and_then(|at| stops.get(at)) {
                    (between_stops(previous, found, zero), at)
                } else {
                    (first.color, 0)
                }
            }
        };
        if held.is_empty() {
            held.push(Stop { at: zero, color: before });
        }
        let mut run = 1_u32;
        let mut next = rest;
        while let Some(stop) = stops.get(next).filter(|stop| stop.at.below(one) && !near(stop.at, one)) {
            match held.last_mut().filter(|held| near(held.at, stop.at)) {
                Some(held) if run >= 2 => held.color = stop.color,
                Some(Stop { at, .. }) => {
                    let at = *at;
                    held.push(Stop { at, color: stop.color });
                    run = 2;
                }
                None => {
                    held.push(*stop);
                    run = 1;
                }
            }
            next = next.saturating_add(1);
        }
        let (end, after) = match stops.get(next) {
            None => (last.color, last.color),
            Some(stop) if near(stop.at, one) => {
                let mut last = stop.color;
                while let Some(same) = stops.get(next.saturating_add(1)).filter(|same| near(same.at, one)) {
                    last = same.color;
                    next = next.saturating_add(1);
                }
                (stop.color, last)
            }
            Some(stop) => {
                let color = next.checked_sub(1).and_then(|at| stops.get(at)).map(|previous| between_stops(previous, stop, one)).absent(Absent::PastEnd, first.color);
                (color, color)
            }
        };
        held.push(Stop { at: one, color: end });
        Some(Even { stops: held, before, after })
    }

    /// 前と後の色の真ん中の色。
    ///
    /// # 契約
    /// - 後: 半分ずつ混ぜた色 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    fn middle(&self) -> Color {
        mixed(self.before, self.after, Real::HALF)
    }

    /// `pieces` 個に等しく分けた一つずつの色。
    ///
    /// # 契約
    /// - 後: 色の変わる位置を挟まない所は真ん中の色、挟む所は重なる長さで重み付けした平均を、混ぜ方 `gamma` で画素にした並び @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (呼ぶ側は [`LONGEST`] まで)
    fn pieces(&self, pieces: u32, gamma: u32) -> Vec<Pixel> {
        let size = Real::ONE / count(pieces);
        let half = size * Real::HALF;
        let mut found = Vec::new();
        let mut rest = self.stops.as_slice();
        let mut piece = 0;
        while let [first, second, ..] = rest {
            let end = (second.at * count(pieces)).floored().clamp(0, pieces.cast_signed()).cast_unsigned();
            while piece < end {
                found.push(pixel(between_stops(first, second, count(piece) * size + half), gamma));
                piece = piece.saturating_add(1);
            }
            if piece >= pieces {
                break;
            }
            let (low, high) = (count(piece) * size, count(piece.saturating_add(1)) * size);
            let (color, after) = weighed(rest, (low, high), count(pieces));
            found.push(pixel(color, gamma));
            rest = after;
            piece = piece.saturating_add(1);
        }
        found
    }
}

/// 位置 `low` から `high` までの、色の変わる位置を挟む所の平均の色と、続きの並び。
///
/// # 契約
/// - 後: 重なる区間の真ん中の色を、長さに `pieces` を掛けた重みで足した色と、`high` を含む区間から後の並び @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (計算するだけ)
fn weighed(stops: &[Stop], (low, high): (Real, Real), pieces: Real) -> (Color, &[Stop]) {
    let mut total = [Real::ZERO; 4];
    let mut rest = stops;
    while let (Some(first), Some(second)) = (rest.first(), rest.get(1)) {
        let more = rest.get(2..).absent(Absent::PastEnd, &[]);
        let start = low.larger(first.at);
        let length = high.smaller(second.at) - start;
        if Real::ZERO.at_most(length) && !length.abs().below(NEAR) {
            let color = between_stops(first, second, length * Real::HALF + start);
            let weight = length * pieces;
            let ([a, b, c, d], [e, f, g, h]) = (total, color);
            total = [a + e * weight, b + f * weight, c + g * weight, d + h * weight];
        }
        // 同じ位置の二色の間には長さが無い。
        let skip = more.first().is_some_and(|third| second.at.equals(third.at));
        if !second.at.below(high) || more.len() <= usize::from(skip) {
            break;
        }
        rest = rest.get(if skip { 2 } else { 1 }..).absent(Absent::PastEnd, &[]);
    }
    (total, rest)
}

/// 最も近い整数 (同じ近さなら大きい方) を、0 から `most` に収めた数。
///
/// # 契約
/// - 後: 収めた整数 @kani(d2d_half_up)
///
/// 篩型で絞らない: 数はどの値でも (範囲の外は端)
#[must_use]
pub fn half_up(value: Real, most: u16) -> u16 {
    let near = value.nearest();
    let up = (Real::from_int(near) - value).equals(-Real::HALF);
    let [low, high, ..] = near.saturating_add(i32::from(up)).clamp(0, i32::from(most)).to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 色 `color` を、混ぜ方 `gamma` の並びの画素にする。
///
/// # 契約
/// - 後: 0 から 1 に収め、sRGB で混ぜた色は透けを掛けてから、光の強さで混ぜた色は明るさのバイトに直してから透けを掛けた画素 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (0 から 1 に収める)
fn pixel(color: Color, gamma: u32) -> Pixel {
    let [red, green, blue, alpha] = color.map(share);
    let full = Real::of(255.0);
    let whole = |value: Real| {
        let [low, _] = half_up(value * full, 255).to_le_bytes();
        low
    };
    let level = whole(alpha);
    if gamma == 0 {
        return [whole(blue * alpha), whole(green * alpha), whole(red * alpha), level];
    }
    let shown = |value: Real| part(displayed(half_up(value * LAST_STEP, 3354)), level);
    [shown(blue), shown(green), shown(red), level]
}

/// 点 `a` と `b` の距離。
///
/// # 契約
/// - 後: 差の二乗の和の平方根 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
fn distance([ax, ay]: [Real; 2], [bx, by]: [Real; 2]) -> Real {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).root()
}

/// 行列 `matrix` で移した、色の変わる向きの線 (始めの点、終わりの点、長さ)。
///
/// # 契約
/// - 後: 終わりの点は、線に垂直な向きを移した向きに沿って直した点。垂直な向きがつぶれれば長さは `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
fn axis(matrix: Matrix, start: [Real; 2], end: [Real; 2]) -> ([Real; 2], [Real; 2], Option<Real>) {
    let ([left, top], [right, bottom]) = (start, end);
    let (from, mut to) = (moved(matrix, start), moved(matrix, end));
    let beside = moved(matrix, [left - (bottom - top), (right - left) + top]);
    let ([x, y], [far, low], [across, down]) = (from, to, beside);
    let (nx, ny) = (across - x, -(down - y));
    let size = (nx * nx + ny * ny).root();
    if !size.is_zero() && size.is_finite() {
        let unit = Real::ONE / size;
        let (nx, ny) = (nx * unit, ny * unit);
        let along = (low - y) * nx + (far - x) * ny;
        if !(along * along).is_zero() {
            to = [along * ny + x, along * nx + y];
        }
    }
    let length = Some(distance(from, to)).filter(|length| Real::ZERO.below(distance(from, beside)) && length.at_most(*length));
    (from, to, length)
}

/// 長さ `length` の線を塗る色の表の長さ。
///
/// # 契約
/// - 後: 線の画素の数 (端の色を続けるなら前と後の色の分を足す) 以上の 2 の冪で、[`LONGEST`] まで。長さが無ければ 1 @kani(d2d_ramp_lengths) @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも
#[must_use]
pub fn table_length(length: Option<Real>, extend: u32) -> u32 {
    let Some(length) = length else { return 1 };
    let whole = length.larger(Real::ZERO).smaller(count(LONGEST)).floored().cast_unsigned();
    let wanted = if extend == CLAMP { whole.saturating_add(2) } else { whole.max(1) };
    wanted.min(LONGEST).next_power_of_two()
}

/// 線 `from` から `to` までの、表の位置 (0 から 1) の係数 (横、縦、原点)。
///
/// # 契約
/// - 拒む: 線の長さが無ければ `None`
/// - 後: 線の始めが表の初めの色の端、終わりが最後の色の端になる係数。線の長さが無ければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
fn coefficients([x, y]: [Real; 2], [far, low]: [Real; 2], length: u32, extend: u32) -> Option<[Real; 3]> {
    let (dx, dy) = (far - x, low - y);
    let square = dy * dy + dx * dx;
    if square.is_zero() || !square.at_most(square) {
        return None;
    }
    let edged = extend == CLAMP && length != 1;
    let (first, last) = if edged { (Real::ONE, count(length.saturating_sub(1))) } else { (Real::ZERO, count(length)) };
    let narrow = edged && length == 2;
    let unit = if narrow { Real::ONE / square.root() } else { (last - first) / square };
    let (across, down) = (dx * unit, dy * unit);
    let origin = if narrow && (dx.is_zero() || dy.is_zero()) { first - (down * y + across * x) } else { first - (dy * y + dx * x) * unit };
    let part = Real::ONE / count(length);
    Some([across * part, down * part, origin * part])
}

impl Path {
    /// 係数 `[across, down, origin]` の、長さ `length` の表の歩き。
    ///
    /// # 契約
    /// - 拒む: 位置が固定小数点に入らなければ `WideSampling`
    /// - 後: 縁が横と縦の向きの長方形で、横だけなら 16.16、縦だけなら [`BAND`] 行ごとに数え直して足し進めた 24.8、他は画素ごとの計算 @test(sake::guests d2dpaint::the_default_host_matches_windows) @test(sake::guests d2dshape::the_default_host_matches_windows)
    fn new([across, down, origin]: [Real; 3], (length, extend): (u32, u32), extent: Extent) -> Result<Path, Refusal> {
        let (Extent { upright, origin: [left, top], end: [right, bottom] }, size) = (extent, count(length));
        match (across.is_zero() || !upright, down.is_zero() || !upright) {
            (false, true) => Ok(Path::Across(Walk::new([left, right], across * size, origin * size - Real::HALF)?)),
            (true, false) => {
                let mut rows = Vec::new();
                let mut value = Real::ZERO;
                for row in top..bottom {
                    value = if row == top || row % BAND == 0 {
                        down * (count(top) + Real::HALF) + origin + down * count(row.wrapping_sub(top))
                    } else {
                        value + down
                    };
                    rows.push(fixed((value * size - Real::HALF) * WEIGHTS)?.nearest());
                }
                Ok(Path::Down(top, rows))
            }
            (true, true) | (false, false) => {
                let path = [across, down, origin];
                let falling = |along: Real, beside: Real| along.below(Real::ZERO) && beside.is_zero();
                let joined = !upright && extend == CLAMP && length == 2 && (falling(across, down) || falling(down, across));
                for corner in [[left, top], [right, top], [left, bottom], [right, bottom]] {
                    fixed(slope(path, corner, size) * WEIGHTS)?;
                }
                Ok(if joined { Path::Joined(path) } else { Path::Slope(path) })
            }
        }
    }
}

/// 32 ビットの整数に直せる数。
const fn fixed(value: Real) -> Result<Real, Refusal> {
    if value.abs().below(OVERFLOW) { Ok(value) } else { Err(Refusal::WideSampling) }
}

/// 斜めの歩き `path` の、画素 (`x`, `y`) の真ん中の表の位置。
///
/// # 契約
/// - 後: 色の真ん中を整数とした位置 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
fn slope([across, down, origin]: [Real; 3], [x, y]: [u32; 2], size: Real) -> Real {
    ((across * (count(x) + Real::HALF) + down * (count(y) + Real::HALF)) + origin) * size - Real::HALF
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
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[must_use]
    pub fn unrounded(&self, at: Point<u32>) -> [u32; 4] {
        let (ends, weight) = self.ends(at.x, at.y);
        weighted_sum(ends.map(|end| end.map(u32::from)), weight)
    }

    fn over(gradient: Gradient, look: &Look, canvas: &Canvas, extent: Extent) -> Result<Ramp, Refusal> {
        let Gradient { stops, gamma, extend, start, end } = gradient;
        if stops.iter().any(|stop| !stop.at.at_most(stop.at)) {
            return Err(Refusal::GradientPosition);
        }
        let stops = if gamma == 0 { stops } else { stops.into_iter().map(|Stop { at, color }| Stop { at, color: converted(Route::Decode, color.map(share)) }).collect() };
        let even = Even::new(stops).ok_or(Refusal::GradientPosition)?;
        let (opacity, upright) = (share(look.opacity), extent.upright);
        let [[x, y], [far, low]] = [start, end];
        let ends = if x.equals(far) && y.equals(low) { None } else { Some(axis(product(look.matrix, canvas.matrix), start, end)) };
        let found = ends.and_then(|(from, to, length)| {
            let length = table_length(length, extend);
            coefficients(from, to, length, extend).map(|path| (path, length))
        });
        let one = || if extend == CLAMP { vec![pixel(even.middle(), gamma)] } else { even.pieces(1, gamma) };
        let Some((path, length)) = found else { return Ok(Ramp { texels: one(), length: 1, extend, opacity, upright, path: Path::Still }) };
        let texels = match (extend, length.checked_sub(2)) {
            (CLAMP, None) => one(),
            (CLAMP, Some(inner)) => core::iter::once(pixel(even.before, gamma)).chain(even.pieces(inner, gamma)).chain([pixel(even.after, gamma)]).collect(),
            (_, _) => even.pieces(length, gamma),
        };
        Ok(Ramp { texels, length, extend, opacity, upright, path: Path::new(path, (length, extend), extent)? })
    }

    /// 表の `at` 番目の色。外は [`Ramp`] の外の塗り方で決まる色。
    ///
    /// # 契約
    /// - 後: 端の色を続けるなら近い端、繰り返すなら余りの、折り返すなら二周で戻る番号の色 @kani(d2d_ramp_places) @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    fn texel(&self, at: i32) -> Pixel {
        self.texels.get(sake_mem::guest::host_len(table_place(at, self.length, self.extend))).copied().absent(Absent::PastEnd, [0; 4])
    }

    /// 色の表の位置 `place` の、色の番号と重み。
    ///
    /// # 契約
    /// - 後: 整数の部分と、256 段の重み。縁が横と縦の向きの長方形なら最も近い重み、他は切り捨てた重み @test(sake::guests d2dshape::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (32 ビットで回る)
    fn placed(&self, place: Real) -> (i32, u8) {
        let whole = place.floored();
        let bias = if self.upright { Real::HALF } else { Real::ZERO };
        split(whole.wrapping_mul(256).wrapping_add(((place - Real::from_int(whole)) * WEIGHTS + bias).floored()))
    }

    /// 画素 (`x`, `y`) の色。
    ///
    /// # 契約
    /// - 後: 隣の二色を 256 段の重みで混ぜ、濃さを掛けた色。縁が横と縦の向きの長方形の他は、重みと混ぜた色の端数を切り捨てる @test(sake::guests d2dpaint::the_default_host_matches_windows) @test(sake::guests d2dshape::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[must_use]
    pub fn at(&self, x: u32, y: u32) -> Pixel {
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
    ///
    /// 篩型で絞らない: 位置はどの値でも
    fn ends(&self, x: u32, y: u32) -> ([Pixel; 2], u8) {
        let (at, weight) = match &self.path {
            Path::Still => (0, 0),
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

/// 二つの色 `ends` を重み `weight` / 256 で混ぜた、256 倍の色。
///
/// # 契約
/// - 後: 丸めない重み付きの和 @kani(d2d_weighted_sums)
///
/// 篩型で絞らない: 数はどの値でも (32 ビットで回る)
#[must_use]
pub fn weighted_sum([[a, b, c, d], [e, f, g, h]]: [[u32; 4]; 2], weight: u8) -> [u32; 4] {
    let mix = |from: u32, to: u32| from.wrapping_mul(256_u32.wrapping_sub(u32::from(weight))).wrapping_add(to.wrapping_mul(u32::from(weight)));
    [mix(a, e), mix(b, f), mix(c, g), mix(d, h)]
}

/// 24.8 の位置の、整数と重み。
///
/// # 契約
/// - 後: 整数の部分と小数の部分 @kani(d2d_walks)
///
/// 篩型で絞らない: 位置はどの値でも
#[must_use]
pub const fn split(place: i32) -> (i32, u8) {
    let [weight, ..] = place.to_le_bytes();
    (place >> 8, weight)
}

/// 長さ `length` の表の、`at` 番目の色の番号。
///
/// # 契約
/// - 後: 表の中の番号 (長さは 1 から [`LONGEST`] に収める)。端の色を続けるなら近い端、繰り返すなら余り、折り返すなら二周で戻る @kani(d2d_ramp_places)
///
/// 篩型で絞らない: 番号はどの値でも
#[must_use]
pub fn table_place(at: i32, length: u32, extend: u32) -> u32 {
    let size = length.clamp(1, LONGEST).cast_signed();
    let last = size.saturating_sub(1);
    let place = match extend {
        CLAMP => at.clamp(0, last),
        WRAP => at.rem_euclid(size),
        _ => {
            let double = size.saturating_mul(2);
            let place = at.rem_euclid(double);
            if place < size { place } else { double.saturating_sub(1).saturating_sub(place) }
        }
    };
    place.max(0).cast_unsigned()
}
