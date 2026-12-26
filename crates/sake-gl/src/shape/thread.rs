//! 滑らかな線の画素 (GL_LINE_SMOOTH。kikizake の opengl の raster-mode-*・raster-open-*・line-aa-wide-*・line-smooth-blend-*、
//! Windows 実機)。

use sake_num::{Absent, OrAbsent};
use crate::number::{narrow, octet, truncated};
use crate::shape::corner::{Corner, zip};
use crate::shape::fill::low;
use crate::shape::smooth::{Place, biased, cut, single, unbiased};

/// 2 の 31 乗。
const HALF_WORD: f32 = 2_147_483_648.0;

/// 滑らかな線の端。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    /// 切り取りの座標。
    pub clip: [f32; 4],
    /// 成分の倍率を掛けた色。
    pub color: [f32; 4],
}

impl End {
    /// 角 `corner` の、倍率 `scales` を掛けた色の端。
    ///
    /// # 契約
    /// - 後: 色だけが倍率を掛けた値 @test(threads_are_cut_by_the_view)
    ///
    /// 篩型で絞らない: どの色でも
    #[must_use]
    pub fn new(corner: &Corner, scales: [f32; 4]) -> End {
        End { clip: corner.clip, color: zip(corner.color, scales, |color, scale| color * scale) }
    }
}

/// 見える範囲の面 `wall` (0 から 5) の、座標 `clip` の内側への長さと、外にあるか。
///
/// # 契約
/// - 後: 左・右・下・上・手前・奥の順。外かは w と座標を直に比べる @test(threads_are_cut_by_the_view)
///
/// 篩型で絞らない: 6 以上の番号は奥の面
fn wall([x, y, z, w]: [f32; 4], wall: u8) -> (f32, bool) {
    let along = match wall >> 1 {
        0 => x,
        1 => y,
        _ => z,
    };
    if wall & 1 == 0 { (along + w, -w > along) } else { (w - along, along > w) }
}

/// 線 `ends` を見える範囲で切る。
///
/// # 契約
/// - 拒む: 一つの面の外に両端があれば `None`
/// - 後: 切った線の両端と、それぞれが初めに見える範囲の外にあったか @test(threads_are_cut_by_the_view)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub fn within(ends: [End; 2]) -> Option<([End; 2], [bool; 2])> {
    let outside = |end: End| (0..6).map(move |at| wall(end.clip, at).1);
    let [first, second] = ends;
    if outside(first).zip(outside(second)).any(|(first, second)| first && second) {
        return None;
    }
    let mut held = ends;
    for (at, is_out) in (0..6).zip(outside(first).zip(outside(second)).map(|(first, second)| first || second)) {
        if !is_out {
            continue;
        }
        let [a, b] = held;
        let [(before, _), (after, _)] = [a, b].map(|end| wall(end.clip, at));
        let toward = |outside: End, inside: End, far: f32, near: f32| {
            let t = near / (near - far);
            let mix = |outside: f32, inside: f32| (outside - inside) * t + inside;
            End { clip: zip(outside.clip, inside.clip, mix), color: zip(outside.color, inside.color, mix) }
        };
        held = match (before < 0.0, after < 0.0) {
            (true, true) => return None,
            (false, false) => held,
            (true, false) => [toward(a, b, before, after), b],
            (false, true) => [a, toward(b, a, after, before)],
        };
    }
    Some((held, [outside(first).any(|out| out), outside(second).any(|out| out)]))
}

/// 破線の模様の、線の始まる所。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Phase {
    /// 模様の番号 (0 から 15)。
    position: u8,
    /// 繰り返しの中の番号。
    count: u8,
}

/// 滑らかな線の破線。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dashes {
    /// 模様。
    pub pattern: u16,
    /// 繰り返し (1 から 255)。
    pub factor: u8,
    /// 線の始まる所。
    pub phase: Phase,
}

impl Dashes {
    /// 線の始まりから `length` の所の画素の、模様に残る割合。
    ///
    /// # 契約
    /// - 後: 0 から 1。隣り合う二つのビットを、画素の掛かる割合で混ぜたもの @test(dashes_blend_neighbouring_bits)
    ///
    /// 篩型で絞らない: どの長さでも
    fn keeps(self, length: f32) -> f32 {
        let factor = f32::from(self.factor);
        let start = (f32::from(self.phase.position) * factor + f32::from(self.phase.count)) - 0.5;
        let at = start + if length > 0.5 { length } else { 0.5 };
        let low = cut(at.floor());
        let (share, inverse) = (at - single(low), 1.0 / factor);
        let bit = |number: i64| if self.pattern >> (cut(single(number) * inverse) & 15) & 1 != 0 { 1.0 } else { 0.0 };
        bit(low) * (1.0 - share) + bit(low.saturating_add(1)) * share
    }

    /// 点 `from` から `to` への線の、次の線の始まる所。
    ///
    /// # 契約
    /// - 後: 切り上げた長さだけ進んだ所 @test(dashes_blend_neighbouring_bits)
    #[must_use]
    pub fn after(&self, from: Place, to: Place) -> Phase {
        let steps = cut(length(from, to).ceil());
        let factor = i64::from(self.factor);
        let position = i64::from(self.phase.position).saturating_add(steps.checked_div(factor).absent(Absent::DividedByZero, 0)) & 15;
        let count = i64::from(self.phase.count).saturating_add(steps).checked_rem(factor).absent(Absent::DividedByZero, 0);
        Phase { position: octet(low(position)), count: octet(low(count)) }
    }
}

/// 二つの点の間の長さ。
///
/// # 契約
/// - 後: 単精度の二乗の和の、倍精度の平方根 @test(dashes_blend_neighbouring_bits)
fn length(from: Place, to: Place) -> f32 {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    narrow(f64::from(dx * dx + dy * dy).sqrt())
}

/// 滑らかな線の太さ。
///
/// # 契約
/// - 後: 0.5 から 10 に止めて 1/8 に丸めた太さ @test(threads_fade_at_their_sides)
///
/// 篩型で絞らない: どの太さでも
#[must_use]
pub(crate) fn thickness(width: f32) -> f32 {
    if width <= 0.5 {
        0.5
    } else if width >= 10.0 {
        10.0
    } else {
        0.5 + ((width - 0.5) / 0.125 + 0.5).trunc() * 0.125
    }
}

/// 線に沿って一画素ずつ歩くものの、今の所。
#[derive(Clone, Copy, Debug)]
struct Step {
    /// 列と上からの行 ([`biased`])。
    at: [i64; 2],
    /// 線の始まりからの、線に沿った長さ。
    along: f32,
    /// 線からの、線を横切る長さ。
    aside: f32,
    /// 短い向きの端数 (2 の -31 乗)。
    fraction: u32,
}

impl Step {
    /// 線の始まりより半画素も手前ではないか。
    ///
    /// # 契約
    /// - 後: 半画素手前より先なら真。数でない値は偽 @test(threads_start_half_a_pixel_before)
    fn is_ahead(&self) -> bool {
        self.along > -0.5
    }

    /// 線の始まりより半画素以上手前か。
    ///
    /// # 契約
    /// - 後: 半画素以上手前なら真。数でない値は偽 @test(threads_start_half_a_pixel_before)
    fn is_behind(&self) -> bool {
        self.along <= -0.5
    }
}

/// 一歩の動き。
#[derive(Clone, Copy, Debug)]
struct Pace {
    /// 列と行。
    by: [i64; 2],
    /// 線に沿った長さ。
    along: f32,
    /// 線を横切る長さ。
    aside: f32,
}

/// 線の歩き方。
#[derive(Clone, Copy, Debug)]
struct Gait {
    /// 斜めの一歩。
    big: Pace,
    /// 真っ直ぐの一歩。
    little: Pace,
    /// 一歩ごとの端数。
    slope: u32,
}

impl Gait {
    /// 端数 `fraction` の歩き方。桁あふれなら斜め。
    ///
    /// # 契約
    /// - 後: 一番上のビットが立っていれば斜めの一歩 @test(threads_fade_at_their_sides)
    ///
    /// 篩型で絞らない: どの値でも
    const fn pace(&self, fraction: u32) -> Pace {
        if fraction >> 31 == 0 { self.little } else { self.big }
    }

    /// 先へ一歩。
    ///
    /// # 契約
    /// - 後: 端数に傾きを足し、桁あふれなら斜めに進む @test(threads_fade_at_their_sides)
    /// - 変える: step
    fn ahead(&self, step: &mut Step) {
        let fraction = step.fraction.wrapping_add(self.slope);
        let Pace { by: [right, down], along, aside } = self.pace(fraction);
        let [x, y] = step.at;
        *step = Step { at: [x.saturating_add(right), y.saturating_add(down)], along: step.along + along, aside: step.aside + aside, fraction: fraction & 0x7fff_ffff };
    }

    /// 後ろへ一歩。
    ///
    /// # 契約
    /// - 後: 端数から傾きを引き、足りなければ斜めに戻る @test(threads_fade_at_their_sides)
    /// - 変える: step
    fn back(&self, step: &mut Step) {
        let fraction = step.fraction.wrapping_sub(self.slope);
        let Pace { by: [right, down], along, aside } = self.pace(fraction);
        let [x, y] = step.at;
        *step = Step { at: [x.saturating_sub(right), y.saturating_sub(down)], along: step.along - along, aside: step.aside - aside, fraction: fraction & 0x7fff_ffff };
    }
}

/// 滑らかな線の画素。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speck {
    /// 列。
    pub x: u32,
    /// 上からの行。
    pub down: u32,
    /// 成分の倍率を掛けた色。アルファには掛かっている割合が掛かっている。
    pub color: [f32; 4],
    /// 線に沿って進んだ画素の数。
    pub steps: i64,
}

/// 点 `ends` を結ぶ、色が `colors` で変わる太さ `width` の線の画素を `each` に渡す。
///
/// # 契約
/// - 後: 線を並べた列ごとに、始まりから一画素ずつ。割合は、横切る長さと両端からの長さと破線で決まり、0 なら渡さない @test(threads_fade_at_their_sides)
///
/// 篩型で絞らない: どの色でも
pub(crate) fn specks([from, to]: [Place; 2], [first, second]: [[f32; 4]; 2], width: f32, dashes: Option<Dashes>, mut each: impl FnMut(&Speck)) {
    let (dx, dy, reach) = (to.x - from.x, to.y - from.y, length(from, to));
    let inverse = if reach == 0.0 { 0.0 } else { 1.0 / reach };
    let (right, down) = (dx * inverse, dy * inverse);
    let level = match (dx > 0.0, dy > 0.0) {
        (true, true) => dx > dy,
        (true, false) => dx > -dy,
        (false, true) => -dx > dy,
        (false, false) => dx < dy,
    };
    let (sx, sy) = (if dx > 0.0 { 1 } else { -1 }, if dy > 0.0 { 1 } else { -1 });
    let (fx, fy) = (single(sx), single(sy));
    let big = Pace { by: [sx, sy], along: fx * right + fy * down, aside: fx * -down + fy * right };
    let little = if level { Pace { by: [sx, 0], along: fx * right, aside: fx * -down } } else { Pace { by: [0, sy], along: fy * down, aside: fy * right } };
    let (major, minor, long, short, sign) = if level { (from.x, from.y, dx, dy, fx) } else { (from.y, from.x, dy, dx, fy) };
    let span = sign * long;
    if span <= 0.0 || !reach.is_finite() {
        return;
    }
    let start = cut(major);
    let offset = if sign > 0.0 { (single(start) + 0.5) - major } else { major - (single(start) + 0.5) };
    let slope = short / span;
    let count = cut(span.ceil()).saturating_add(1);
    let rows = (sign * width * reach / long).ceil();
    let across = minor + offset * slope - rows * 0.5;
    let begun = cut(across);
    let gait = Gait { big, little, slope: truncated(slope * HALF_WORD).cast_unsigned() };
    let at = if level { [start, begun] } else { [begun, start] };
    let [x, y] = at.map(|at| single(at) + 0.5);
    let (ex, ey) = (x - from.x, y - from.y);
    let mut row = Step { at, along: ey * down + ex * right, aside: ex * -down + ey * right, fraction: truncated((across - single(begun)) * HALF_WORD).cast_unsigned() };
    let change = zip(second, first, |second, first| (second - first) * (1.0 / span));
    let (half, last) = (0.5 * width - 0.5, reach - 0.5);
    for _ in 0..cut(rows).saturating_add(1) {
        while row.is_ahead() {
            gait.back(&mut row);
        }
        while row.is_behind() {
            gait.ahead(&mut row);
        }
        let (mut step, mut color) = (row, first);
        for steps in 0..count {
            let side = if step.aside > half {
                (half - step.aside) + 1.0
            } else if step.aside < -half {
                (step.aside + half) + 1.0
            } else {
                1.0
            };
            let faded = if side < 0.0 {
                side
            } else if step.along < 0.5 {
                side * (step.along + 0.5)
            } else if step.along > last {
                side * ((last - step.along) + 1.0)
            } else {
                side
            };
            let cover = match dashes {
                Some(dashes) if faded > 0.0 => faded * dashes.keeps(step.along),
                _ => faded,
            };
            let [x, y] = step.at;
            if let (true, Some(x), Some(down)) = (cover > 0.0, unbiased(x), unbiased(y)) {
                let [red, green, blue, alpha] = color;
                each(&Speck { x, down, color: [red, green, blue, alpha * cover], steps });
            }
            color = zip(color, change, |color, change| color + change);
            gait.ahead(&mut step);
        }
        let [x, y] = row.at;
        row = if level { Step { at: [x, y.saturating_add(1)], along: row.along + down, aside: row.aside + right, ..row } } else { Step { at: [x.saturating_add(1), y], along: row.along + right, aside: row.aside - down, ..row } };
    }
}

/// 細い線の速い道の画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fleck {
    /// 列。
    pub x: u32,
    /// 上からの行。
    pub down: u32,
    /// 色 (成分の値の 65536 倍)。
    pub color: [i32; 3],
    /// アルファ。
    pub alpha: u8,
    /// 重み。
    pub weight: u8,
}

/// 座標の整数の部分と、1/256 の端数。
///
/// # 契約
/// - 後: 32768 から 65535 の単精度の値の、整数の部分と下の 8 ビット @test(thin_threads_split_two_pixels)
///
/// 篩型で絞らない: どの座標でも
fn split(value: f32) -> (i64, i64) {
    let bits = value.to_bits();
    (i64::from((bits & 0x007f_ff00 | 0x0080_0000) >> 8), i64::from(bits & 0xff))
}

/// 65536 倍の値 `value` の、整数の部分の下の 8 ビット。
///
/// # 契約
/// - 後: 下から 3 番目のバイト @test(thin_threads_split_two_pixels)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub const fn upper(value: i32) -> u8 {
    let [_, _, byte, _] = value.to_le_bytes();
    byte
}

/// 点 `ends` を結ぶ太さ 1 の線の画素を、アルファの無い面への速い道で `each` に渡す。`limit` は面の幅と高さ、`scale` はアルファの倍率。
///
/// # 契約
/// - 後: 一歩ごとに隣り合う二つの画素。二つの重みの和は 255 @test(thin_threads_split_two_pixels)
///
/// 篩型で絞らない: どの色でも
pub(crate) fn flecks([from, to]: [Place; 2], [first, second]: [[f32; 4]; 2], scale: f32, [wide, high]: [u32; 2], mut each: impl FnMut(&Fleck)) {
    let far = |from: f32, to: f32| i64::from(to.to_bits()).saturating_sub(i64::from(from.to_bits()));
    let (dx, dy) = (far(from.x, to.x), far(from.y, to.y));
    let level = dx.saturating_abs() > dy.saturating_abs();
    let ([m0, n0], [m1, n1], distance, limit) = if level { ([from.x, from.y], [to.x, to.y], dx, high) } else { ([from.y, from.x], [to.y, to.x], dy, wide) };
    let step = distance.signum();
    // 端は、菱形を出た後の画素。
    let past = |major: f32, minor: f32| {
        let ((whole, part), (_, side)) = (split(major), split(minor));
        let side = side.saturating_sub(128).saturating_abs();
        if step > 0 { whole.saturating_add(i64::from(part.saturating_add(side) > 256)) } else { whole.saturating_sub(i64::from(side > part)) }
    };
    let (start, end) = (past(m0, n0), past(m1, n1));
    let (dm, dn) = (m1 - m0, n1 - n0);
    let slope = (1.0 / dm) * dn;
    let lines = biased(0, limit);
    let last = lines.end.saturating_sub(1);
    let (whole, part) = split(((single(start) + 0.5) - m0) * slope + n0);
    let (mut minor, mut fraction) = if whole < lines.start {
        (lines.start, 0)
    } else if whole > last {
        (last, 0xff << 23)
    } else {
        (whole, part << 23)
    };
    let turn = i64::from(truncated(slope.abs() * HALF_WORD));
    let each_step = 1.0 / dm.abs();
    let change = |from: f32, to: f32, scale: f32| if to - from == 0.0 { 0 } else { truncated((to - from) * each_step * scale) };
    let ([r0, g0, b0, a0], [r1, g1, b1, a1]) = (first, second);
    let opaque = 16_711_680.0 / scale;
    let mut color = [r0, g0, b0].map(|part| truncated(part * 65536.0));
    let mut alpha = truncated(a0 * opaque);
    let ([dr, dg, db], da) = ([change(r0, r1, 65536.0), change(g0, g1, 65536.0), change(b0, b1, 65536.0)], change(a0, a1, opaque));
    for at in 0..end.saturating_sub(start).saturating_mul(step) {
        let major = start.saturating_add(at.saturating_mul(step));
        let weight = octet(low(fraction >> 23));
        let mut put = |line: i64, weight: u8| {
            let (x, y) = if level { (major, line) } else { (line, major) };
            if let (Some(x), Some(down)) = (unbiased(x), unbiased(y)) {
                each(&Fleck { x, down, color, alpha: upper(alpha), weight });
            }
        };
        put(minor, !weight);
        if minor < last {
            put(minor.saturating_add(1), weight);
        }
        let [red, green, blue] = color;
        color = [red.wrapping_add(dr), green.wrapping_add(dg), blue.wrapping_add(db)];
        alpha = alpha.wrapping_add(da);
        let next = if dn < 0.0 { fraction.saturating_sub(turn) } else { fraction.saturating_add(turn) };
        minor = minor.saturating_add(next >> 31);
        fraction = next & 0x7fff_ffff;
    }
}

#[cfg(test)]
mod tests {
    use super::{Dashes, End, Fleck, Phase, Step, flecks, specks, thickness, upper, within};
    use crate::shape::smooth::{BIAS, Place};

    fn at(x: f32, y: f32) -> Place {
        Place { x: BIAS + x, y: BIAS + y }
    }

    #[test]
    fn threads_start_half_a_pixel_before() {
        let step = |along: f32| Step { at: [0, 0], along, aside: 0.0, fraction: 0 };
        assert_eq!([0.0, -0.5, -0.75, f32::NAN].map(|along| (step(along).is_ahead(), step(along).is_behind())), [(true, false), (false, true), (false, true), (false, false)]);
    }

    #[test]
    fn threads_are_cut_by_the_view() {
        let end = |x: f32| End { clip: [x, 0.0, 0.0, 1.0], color: [x; 4] };
        assert_eq!(within([end(0.0), end(0.5)]), Some(([end(0.0), end(0.5)], [false, false])));
        assert_eq!(within([end(-3.0), end(1.0)]), Some(([end(-1.0), end(1.0)], [true, false])));
        assert_eq!((within([end(0.0), end(2.0)]).map(|(ends, cut)| (ends[1].clip[0], cut)), within([end(2.0), end(3.0)])), (Some((1.0, [false, true])), None));
        let corner = crate::shape::corner::Corner { clip: [1.0; 4], color: [0.5; 4], eye: 0.0, fog: 1.0, coords: [0.0; 4], inner: [0.0; 6], edge: true };
        assert_eq!(End::new(&corner, [2.0, 4.0, 6.0, 8.0]).color, [1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn dashes_blend_neighbouring_bits() {
        let dashes = Dashes { pattern: 0b01, factor: 2, phase: Phase::default() };
        assert_eq!([dashes.keeps(0.0), dashes.keeps(1.5), dashes.keeps(2.0), dashes.keeps(2.5)], [1.0, 1.0, 0.5, 0.0]);
        let next = dashes.after(at(0.0, 0.0), at(3.0, 4.0));
        assert_eq!(next, Phase { position: 2, count: 1 });
        assert_eq!(super::length(at(0.0, 0.0), at(3.0, 4.0)), 5.0);
    }

    #[test]
    fn threads_fade_at_their_sides() {
        assert_eq!([0.1, 1.06, 1.07, 20.0].map(thickness), [0.5, 1.0, 1.125, 10.0]);
        let mut seen = Vec::new();
        specks([at(1.5, 2.5), at(4.5, 2.5)], [[0.0; 4], [3.0, 0.0, 0.0, 3.0]], 1.0, None, |speck| seen.push((speck.x, speck.down, speck.color[0])));
        seen.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(seen, [(1, 2, 0.0), (2, 2, 1.0), (3, 2, 2.0), (4, 2, 3.0)]);
        for to in [at(1.5, 1.5), at(1.5, 6.5), at(6.0, 4.0), at(0.0, 0.0)] {
            let mut most = 0.0f32;
            specks([at(1.5, 1.5), to], [[1.0; 4]; 2], 2.0, None, |speck| most = most.max(speck.color[3]));
            assert!(most <= 1.0 && (most > 0.5) == (to != at(1.5, 1.5)));
        }
    }

    #[test]
    fn thin_threads_split_two_pixels() {
        assert_eq!((super::split(BIAS + 3.25), upper(0x0012_3456)), ((40_963, 64), 0x12));
        let mut seen: Vec<Fleck> = Vec::new();
        flecks([at(0.5, 2.25), at(3.5, 2.25)], [[255.0; 4]; 2], 255.0, [8, 8], |fleck| seen.push(*fleck));
        assert_eq!(seen.iter().map(|fleck| (fleck.x, fleck.down, fleck.weight, fleck.alpha)).collect::<Vec<_>>(), [(0, 2, 191, 255), (0, 3, 64, 255), (1, 2, 191, 255), (1, 3, 64, 255), (2, 2, 191, 255), (2, 3, 64, 255)]);
        let mut count = 0;
        flecks([at(2.5, 7.75), at(2.5, 1.75)], [[255.0; 4]; 2], 255.0, [8, 8], |_| count += 1);
        assert_eq!(count, 12);
    }
}

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random {
    use proptest::prelude::*;

    use super::{Dashes, Phase};
    use crate::shape::smooth::{BIAS, Place};

    proptest! {
        /// 次の線の始まりは、模様の番号と繰り返しの中に収まる。
        #[test]
        fn phases_stay_in_the_pattern(factor in 1u8.., x in -3000.0f32..3000.0, y in -3000.0f32..3000.0) {
            let dashes = Dashes { pattern: 0x5555, factor, phase: Phase::default() };
            let (from, to) = (Place { x: BIAS, y: BIAS }, Place { x: BIAS + x, y: BIAS + y });
            let next = dashes.after(from, to);
            prop_assert!(next.position < 16 && next.count < factor);
            prop_assert_eq!(dashes.after(from, from), Phase::default());
        }
    }
}
