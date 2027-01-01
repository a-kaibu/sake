//! Crop と 2D アフィン変換の画素。式は Windows 実機の画素 (guest/d2daffine.golden、guest/d2dcompose.golden) の全てに合う。
//!
//! 長さは 1/4 画素の整数で持ち、入力の上の位置は 1/8 画素の整数になるので、重みと透けの掛け算は誤差無しで計算できる。

use sake_geom::Point;
use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_save::Save;

use crate::image::{Image, Pixel};
use crate::matrix::Matrix;
use crate::real::Real;

#[cfg(test)]
mod tests;

/// 受ける長さの限り (画素)。これより大きい値は測っていない。
const LIMIT: f32 = 1_000_000.0;

/// 1/4 画素の整数にした `value`。1/4 の倍数でないか大きすぎれば `None`。
///
/// # 契約
/// - 後: 答えの 1/4 倍は元の値 @test(sake_vector::effect::shapes::tests::quarters_are_exact)
#[must_use]
pub fn quarters(value: Real) -> Option<i32> {
    let scaled = value.times_plus(Real::of(4.0), Real::ZERO);
    let whole = scaled.floored();
    (value.is_finite() && value.abs().at_most(Real::of(LIMIT)) && Real::from_int(whole).equals(scaled)).then_some(whole)
}

/// Crop の長方形の値を 1/4 画素の左、上、右、下にする。切り抜かない印の ±FLT_MAX はそのまま端にする。
///
/// # 契約
/// - 後: 左右と上下は小さい方が先 @test(sake_vector::effect::shapes::tests::crop_areas_are_sorted_quarters) @test(sake::guests d2daffine::the_default_host_matches_windows)
#[must_use]
pub fn cropping(rect: [Real; 4]) -> Option<[i32; 4]> {
    let far = Real::of(f32::MAX);
    let edge = |value: Real| match (value.equals(far), value.equals(far.minus())) {
        (true, _) => Some(i32::MAX),
        (_, true) => Some(i32::MIN),
        (false, false) => quarters(value),
    };
    let [left, top, right, bottom] = rect.map(edge);
    let (left, top, right, bottom) = (left?, top?, right?, bottom?);
    Some([left.min(right), top.min(bottom), left.max(right), top.max(bottom)])
}

/// `value * share / 256` を最も近い整数 (同じ近さなら偶数) にする。
fn shared(value: u8, share: u32) -> u8 {
    let total = u32::from(value).saturating_mul(share);
    let (base, rest) = (total / 256, total % 256);
    let up = rest > 128 || (rest == 128 && base % 2 == 1);
    u8::clamped(base.saturating_add(u32::from(up)))
}

/// 画素 `at` の一つの軸の割合。二つの端の割合の積 (16 分の幾つか)。
fn axis(index: u32, (low, high): (i32, i32), hard: bool) -> u32 {
    let start = i64::from(index).saturating_mul(4);
    let (low, high) = (i64::from(low), i64::from(high));
    let center = start.saturating_add(2);
    if center <= low || center > high {
        return 0;
    }
    if hard {
        return 16;
    }
    let near = start.saturating_add(4).saturating_sub(low).clamp(0, 4);
    let far = high.saturating_sub(start).clamp(0, 4);
    u32::clamped(near.saturating_mul(far))
}

/// 切り抜き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trim {
    /// 残す範囲の左、上、右、下 (1/4 画素)。
    pub area: [i32; 4],
    /// 縁を固くする。
    pub hard: bool,
}

/// `image` を `trim` の長方形で切り抜いた、同じ大きさの画。`hard` でなければ縁の画素は掛かる割合で薄くする。
///
/// # 契約
/// - 後: 中心が長方形の左と上より右下で、右と下以下の画素だけが残る @test(sake_vector::effect::shapes::tests::cropped_pixels_follow_the_coverage) @test(sake::guests d2daffine::the_default_host_matches_windows)
#[must_use]
pub fn cropped(image: &Image, trim: Trim) -> Option<Image> {
    let Trim { area: [left, top, right, bottom], hard } = trim;
    let [width, height] = image.pixels();
    let mut made = Image::new([width, height], image.format())?;
    for y in 0..height {
        for x in 0..width {
            let at = Point { x, y };
            let share = axis(x, (left, right), hard).saturating_mul(axis(y, (top, bottom), hard));
            let pixel = image.color(at).absent(Absent::PastEnd, [0; 4]);
            made.paint(at, pixel.map(|value| shared(value, share)));
        }
    }
    Some(made)
}

/// 測った 2D アフィン変換。軸を入れ替えるか保つ、拡大が 0.5 か 1 か 2 の行列と、1/4 画素の倍数の平行移動。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Warp {
    /// m11、m12、m21、m22 の 2 倍。
    halves: [i32; 4],
    /// dx と dy の 4 倍。
    shift: [i32; 2],
}

/// SetValue に渡した行列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Given {
    /// m11、m12、m21、m22、dx、dy。
    pub matrix: Matrix,
}

/// SetValue で選んだ引き方と縁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    /// 最も近い画素で引く。
    pub nearest: bool,
    /// 縁を固くする。
    pub hard: bool,
}

/// 2D アフィン変換の引き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sampling {
    /// 線形、縁は透けた黒へ移る。
    Linear,
    /// 最も近い画素。
    Nearest,
    /// 線形、縁の画素を外へ延ばして、中だけを描く。
    Hard,
}

impl Sampling {
    /// 引き方と縁の番号の組の引き方。最も近い画素の固い縁は測っていない。
    ///
    /// # 契約
    /// - 後: 両方を指定した組は `None` @test(sake_vector::effect::shapes::tests::nearest_hard_is_unmeasured)
    #[must_use]
    pub const fn of(choice: Choice) -> Option<Sampling> {
        match (choice.nearest, choice.hard) {
            (false, false) => Some(Sampling::Linear),
            (true, false) => Some(Sampling::Nearest),
            (false, true) => Some(Sampling::Hard),
            (true, true) => None,
        }
    }
}

/// 行列の一つの要素の 2 倍。0、±0.5、±1、±2 の他は `None`。
fn halved(value: Real) -> Option<i32> {
    let twice = value.times_plus(Real::of(2.0), Real::ZERO);
    let whole = twice.floored();
    (Real::from_int(whole).equals(twice) && matches!(whole.unsigned_abs(), 0 | 1 | 2 | 4)).then_some(whole)
}

/// Scale の倍率と、動かない点。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Scaling {
    /// 横と縦の倍率。
    pub scale: [Real; 2],
    /// 中心。
    pub center: [Real; 2],
}

impl Scaling {
    /// 1 倍で原点が中心 (既定)。
    pub const IDENTITY: Scaling = Scaling { scale: [Real::ONE; 2], center: [Real::ZERO; 2] };

    /// 同じ画を作る変換。測っていない倍率か中心は `None`。
    ///
    /// # 契約
    /// - 後: 倍率が正の測った値の組だけ変換になり、中心は動かない @test(sake_vector::effect::shapes::tests::scaling_keeps_its_center)
    #[must_use]
    pub fn warp(self) -> Option<Warp> {
        let Scaling { scale: [sx, sy], center: [cx, cy] } = self;
        (Real::ZERO.below(sx) && Real::ZERO.below(sy)).then_some(())?;
        let [dx, dy] = [cx.times_plus(sx.minus(), cx), cy.times_plus(sy.minus(), cy)];
        Warp::of(Given { matrix: [sx, Real::ZERO, Real::ZERO, sy, dx, dy] })
    }
}

impl Warp {
    /// 変えない変換 (既定)。
    pub const IDENTITY: Warp = Warp { halves: [2, 0, 0, 2], shift: [0, 0] };

    /// 行列 (m11、m12、m21、m22、dx、dy) の変換。測っていない行列は `None`。
    ///
    /// # 契約
    /// - 後: 行も列も 0 でない要素が一つだけの行列 @test(sake_vector::effect::shapes::tests::only_measured_matrices_warp)
    #[must_use]
    pub fn of(given: Given) -> Option<Warp> {
        let Given { matrix: [m11, m12, m21, m22, dx, dy] } = given;
        let halves = [halved(m11)?, halved(m12)?, halved(m21)?, halved(m22)?];
        let [a, b, c, d] = halves.map(|held| held != 0);
        ((a && d && !b && !c) || (!a && !d && b && c)).then_some(())?;
        Some(Warp { halves, shift: [quarters(dx)?, quarters(dy)?] })
    }

    /// 軸を保ち向きも変えないか。
    const fn upright(self) -> bool {
        let [a, _, _, d] = self.halves;
        a > 0 && d > 0
    }

    /// 出力の範囲 (左、上、右、下)。入力を半画素ずつ広げた長方形を移した所を囲む画素。
    fn bounds(self, [width, height]: [u32; 2]) -> Option<[i32; 4]> {
        let [a, b, c, d] = self.halves.map(i64::from);
        let [dx, dy] = self.shift.map(i64::from);
        // 端は半画素を単位に -1 と 2w+1。行列の 2 倍との積は 1/4 画素になる。
        let ends = |size: u32| [-1, i64::from(size).saturating_mul(2).saturating_add(1)];
        let ([u0, u1], [v0, v1]) = (ends(width), ends(height));
        let along = |first: i64, second: i64, shift: i64| {
            let corners = [(u0, v0), (u1, v0), (u0, v1), (u1, v1)].map(|(u, v)| first.saturating_mul(u).saturating_add(second.saturating_mul(v)).saturating_add(shift));
            let [one, two, three, four] = corners;
            (one.min(two).min(three.min(four)), one.max(two).max(three.max(four)))
        };
        let ((left, right), (top, bottom)) = (along(a, c, dx), along(b, d, dy));
        let whole = [left.div_euclid(4), top.div_euclid(4), right.saturating_add(3).div_euclid(4), bottom.saturating_add(3).div_euclid(4)];
        let [left, top, right, bottom] = whole.map(|edge| i32::try_from(edge).ok());
        Some([left?, top?, right?, bottom?])
    }

    /// 出力の画素 (`x`, `y`) の中心に当たる入力の位置 (1/8 画素)。
    fn source(self, (x, y): (i32, i32)) -> (i64, i64) {
        let [a, b, c, d] = self.halves.map(i64::from);
        let [dx, dy] = self.shift.map(i64::from);
        let across = i64::from(x).saturating_mul(4).saturating_add(2).saturating_sub(dx);
        let down = i64::from(y).saturating_mul(4).saturating_add(2).saturating_sub(dy);
        // 1/4 画素の長さを要素 (2 倍の値) で割ると 1/2 画素が単位になる。要素は 4 の約数なので 4 倍してから割り切れる。
        let divided = |length: i64, by: i64| length.saturating_mul(4).checked_div(by).absent(Absent::OutOfRange, 0);
        if a == 0 { (divided(down, b), divided(across, c)) } else { (divided(across, a), divided(down, d)) }
    }
}

/// 入力の位置 (1/8 画素) の色。
fn taken(image: &Image, sampling: Sampling, (u, v): (i64, i64)) -> Pixel {
    let [width, height] = image.pixels().map(i64::from);
    let inside = u >= 0 && v >= 0 && u < width.saturating_mul(8) && v < height.saturating_mul(8);
    let at = |x: i64, y: i64| {
        let held = u32::try_from(x).ok().zip(u32::try_from(y).ok());
        held.and_then(|(x, y)| image.color(Point { x, y })).absent(Absent::PastEnd, [0; 4])
    };
    match sampling {
        // 左と上の端にちょうど当たる点は透けた黒になる。
        Sampling::Nearest if inside && u > 0 && v > 0 => at(u.div_euclid(8), v.div_euclid(8)),
        Sampling::Nearest => [0; 4],
        Sampling::Hard if !inside => [0; 4],
        Sampling::Linear | Sampling::Hard => {
            let (s, t) = (u.saturating_sub(4), v.saturating_sub(4));
            let (x, y) = (s.div_euclid(8), t.div_euclid(8));
            let (fx, fy) = (s.rem_euclid(8), t.rem_euclid(8));
            let clamped = |x: i64, y: i64| if sampling == Sampling::Hard { at(x.clamp(0, width.saturating_sub(1)), y.clamp(0, height.saturating_sub(1))) } else { at(x, y) };
            let (right, below) = (x.saturating_add(1), y.saturating_add(1));
            let (gx, gy) = (8_i64.saturating_sub(fx), 8_i64.saturating_sub(fy));
            let taps = [(clamped(x, y), gx.saturating_mul(gy)), (clamped(right, y), fx.saturating_mul(gy)), (clamped(x, below), gx.saturating_mul(fy)), (clamped(right, below), fx.saturating_mul(fy))];
            let mut sums = [0_i64; 4];
            for (pixel, weight) in taps {
                for (sum, value) in sums.iter_mut().zip(pixel) {
                    *sum = sum.saturating_add(i64::from(value).saturating_mul(weight));
                }
            }
            // 切り捨てる。
            sums.map(|sum| u8::clamped(sum.div_euclid(64)))
        }
    }
}

/// `image` を `warp` で移した画と、その左上が置かれる所 (入力の左上からの画素)。軸を保たない変換は線形の引き方だけを測った。
///
/// # 契約
/// - 後: 画素ごとに中心に当たる入力の位置の色 @test(sake_vector::effect::shapes::tests::the_identity_keeps_the_picture) @test(sake::guests d2daffine::the_default_host_matches_windows)
#[must_use]
pub fn warped(image: &Image, warp: Warp, sampling: Sampling) -> Option<(Image, [i32; 2])> {
    (warp.upright() || sampling == Sampling::Linear).then_some(())?;
    let [left, top, right, bottom] = warp.bounds(image.pixels())?;
    let pixels = [right.saturating_sub(left), bottom.saturating_sub(top)].map(|side| u32::try_from(side).ok());
    let [width, height] = pixels;
    let mut made = Image::new([width?, height?], image.format())?;
    let [width, height] = made.pixels();
    for y in 0..height {
        for x in 0..width {
            let place = (left.saturating_add_unsigned(x), top.saturating_add_unsigned(y));
            made.paint(Point { x, y }, taken(image, sampling, warp.source(place)));
        }
    }
    Some((made, [left, top]))
}
