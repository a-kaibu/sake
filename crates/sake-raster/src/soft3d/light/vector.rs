//! 三つ組の数の計算。

use super::*;

pub(super) const fn dot([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> f32 {
    ax * bx + ay * by + az * bz
}

pub(super) const fn plus([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ax + bx, ay + by, az + bz]
}

pub(super) const fn minus([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ax - bx, ay - by, az - bz]
}

pub(super) const fn times([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ax * bx, ay * by, az * bz]
}

pub(super) fn length(v: Vector) -> f32 {
    libm::sqrtf(dot(v, v))
}

/// 三つの行それぞれとの内積。
pub(super) fn turned(v: Vector, rows: &[Vector; 3]) -> Vector {
    rows.map(|row| dot(v, row))
}

/// 行ベクトルに、三つの行の行列を右から掛ける。
pub(super) fn through([x, y, z]: Vector, [first, second, third]: &[Vector; 3]) -> Vector {
    plus(plus(first.map(|part| part * x), second.map(|part| part * y)), third.map(|part| part * z))
}

pub(super) fn divided(v: Vector, size: f32) -> Vector {
    let share = 1.0 / size;
    v.map(|part| part * share)
}

pub(super) fn unit(v: Vector) -> Option<Vector> {
    let size = length(v);
    if size == 0.0 { None } else { Some(divided(v, size)) }
}

/// 色 `one` と `other` の積に `share` を掛けて足す。
pub(super) fn add(sum: &mut Vector, one: Vector, other: Vector, share: f32) {
    for (slot, part) in sum.iter_mut().zip(times(one, other)) {
        *slot += part * share;
    }
}

/// 色の赤・緑・青を 0 から 1 に。
pub(super) fn channels(color: u32) -> Vector {
    let [blue, green, red, _] = color.to_le_bytes();
    [red, green, blue].map(|part| f32::from(part) / 255.0)
}

/// 3x3 の行列の逆行列。余因子で求め、各演算は単精度で丸める。
pub(super) fn inverse([[a, b, c], [d, e, f], [g, h, i]]: &[Vector; 3]) -> [Vector; 3] {
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if det == 0.0 || !det.is_finite() {
        return [[0.0; 3]; 3];
    }
    let share = 1.0 / det;
    [
        [(e * i - f * h) * share, (c * h - b * i) * share, (b * f - c * e) * share],
        [(f * g - d * i) * share, (a * i - c * g) * share, (c * d - a * f) * share],
        [(d * h - e * g) * share, (b * g - a * h) * share, (a * e - b * d) * share],
    ]
}

/// 0 から 1 の浮動小数点を、255 倍して最も近い 8 ビットのチャンネルに。真ん中なら偶数へ丸める。
pub(super) fn nearest(value: f32) -> u32 {
    truncate((value.clamp(0.0, 1.0) * 255.0).round_ties_even()).map(u32::clamped).absent(Absent::OutOfRange, 0)
}

/// 赤・緑・青のチャンネルを、アルファが 0 の一語に並べる。
pub(super) const fn packed([red, green, blue]: [u32; 3]) -> u32 {
    red << 16 | green << 8 | blue
}
