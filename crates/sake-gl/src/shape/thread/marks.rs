//! 滑らかな線の画素と、その範囲。

use super::*;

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
pub(super) fn split(value: f32) -> (i64, i64) {
    let bits = value.to_bits();
    (i64::from((bits & 0x007f_ff00 | 0x0080_0000) >> 8), i64::from(bits & 0xff))
}

/// 65536 倍の値 `value` の、整数の部分の下の 8 ビット。
///
/// # 契約
/// - 後: 下から 3 番目のバイト @test(thin_threads_split_two_pixels)
#[must_use]
pub const fn upper(value: i32) -> u8 {
    let [_, _, byte, _] = value.to_le_bytes();
    byte
}

/// 点 `ends` を結ぶ太さ 1 の線の画素を、アルファの無い面への速い道で `each` に渡す。`limit` は面の幅と高さ、`scale` はアルファの倍率。
///
/// # 契約
/// - 後: 一歩ごとに隣り合う二つの画素。二つの重みの和は 255 @test(thin_threads_split_two_pixels)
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
    let lines = biased(0..limit);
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
