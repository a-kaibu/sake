//! 回転の行列と四元数、二次元の変換。

use sake_num::{Absent, OrAbsent};
use sake_float::{Angle, Floats, Single, Wide};
use crate::matrix::{Matrix, after, identity, multiply, scaling, transpose};
use crate::vector::normalize3;

/// 0.5。
const HALF: u32 = 0x3F00_0000;
/// 2 / π。
const QUADRANTS_PER_RADIAN: u32 = 0x3F22_F983;
/// 2^23。足して引くと整数へ丸まり、足した値のビットの下位に整数が現れる。
const TWO_TO_23: u32 = 0x4B00_0000;
/// π / 2 を、整数を掛けても丸めの出ない短い数に分けたもの (大きい順)。
const QUARTER_TURN: [u32; 4] = [0x3FC9_0000, 0x39FD_A000, 0x33A2_2000, 0x2C34_611A];
/// sin の多項式の係数 (次数の高い順、最後の 1 まで)。
const SINE: [u32; 4] = [0xB94C_A1F0, 0x3C08_839D, 0xBE2A_AAA3, 0x3F80_0000];
/// cos の多項式の係数 (次数の高い順、最後の 1 まで)。
const COSINE: [u32; 5] = [0x37CC_F5CE, 0xBAB6_061A, 0x3D2A_AAA5, 0xBF00_0000, 0x3F80_0000];

/// 単精度へ丸めた sin と cos (FSINCOS)。`order` は、一つの関数の中で何番目に回す角か。
///
/// # 契約
/// - 後: 単精度へ丸めた sin と cos。範囲の外の角は、`order` の一つを積み残しに数える @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn sin_cos(angle: Single, order: Angle) -> (Single, Single) {
    let (sin, cos) = angle.wide().sin_cos(order);
    let cos = cos.single();
    (sin.single(), cos)
}

/// 半分の角の sin と cos の近似: 象限へ簡約してから多項式で求める。角が大きすぎると値は意味を失うが、実機も同じ手順で
/// 同じ値になる。
///
/// # 契約
/// - 後: 半分の角の sin と cos の近似で、答えのビットまで実機と同じ @test(sake::guests dxmath::the_default_host_matches_windows)
fn half_angle(angle: Single) -> (Single, Single) {
    let half = angle * angle.like(HALF);
    let size = half.abs();
    let shifted = size * size.like(QUADRANTS_PER_RADIAN) + size.like(TWO_TO_23);
    let turns = shifted - size.like(TWO_TO_23);
    let rest = QUARTER_TURN.iter().fold(size, |rest, part| rest - turns * size.like(*part));
    let square = rest * rest;
    let sin = horner(square, SINE) * rest;
    let cos = horner(square, COSINE);
    let quadrant = shifted.bits();
    let (sin, cos) = if quadrant & 1 == 0 { (sin, cos) } else { (cos, sin) };
    let (lower, left) = (quadrant & 2 != 0, quadrant.wrapping_add(1) & 2 != 0);
    (sin.negated_if(lower != half.negative()), cos.negated_if(left))
}

/// 多項式の値 (係数は次数の高い順)。
///
/// # 契約
/// - 後: 最も高い次数の係数から順に求めた多項式の値 @test(sake::guests dxmath::the_default_host_matches_windows)
fn horner<const N: usize>(at: Single, coefficients: [u32; N]) -> Single {
    let mut each = coefficients.iter();
    let first = at.like(each.next().copied().absent(Absent::Empty, 0));
    each.fold(first, |value, coefficient| value * at + at.like(*coefficient))
}

/// x 軸の回りの回転。
///
/// # 契約
/// - 後: x 軸の回りの回転の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn rotation_x(floats: Floats, angle: Single) -> Matrix {
    let (sin, cos) = sin_cos(angle, Angle::First);
    let (o, i) = (floats.zero(), floats.one());
    [[i, o, o, o], [o, cos, sin, o], [o, -sin, cos, o], [o, o, o, i]]
}

/// y 軸の回りの回転。
///
/// # 契約
/// - 後: y 軸の回りの回転の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn rotation_y(floats: Floats, angle: Single) -> Matrix {
    let (sin, cos) = sin_cos(angle, Angle::First);
    let (o, i) = (floats.zero(), floats.one());
    [[cos, o, -sin, o], [o, i, o, o], [sin, o, cos, o], [o, o, o, i]]
}

/// z 軸の回りの回転。
///
/// # 契約
/// - 後: z 軸の回りの回転の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn rotation_z(floats: Floats, angle: Single, order: Angle) -> Matrix {
    let (sin, cos) = sin_cos(angle, order);
    let (o, i) = (floats.zero(), floats.one());
    [[cos, sin, o, o], [-sin, cos, o, o], [o, o, i, o], [o, o, o, i]]
}

/// 軸 `axis` の回りの回転。
///
/// # 契約
/// - 後: 軸の回りの回転の行列。軸の長さは 1 にしてから使う @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn rotation_axis(floats: Floats, axis: [Single; 3], angle: Single) -> Matrix {
    let (sin, cos) = sin_cos(angle, Angle::First);
    let (sin, cos) = (sin.wide(), cos.wide());
    let rest = (floats.one().wide() - cos).stored();
    let [x, y, z] = normalize3(floats, axis).map(Single::wide);
    let along = |a: Wide| ((a * a) * rest + cos).single();
    let across = |a: Wide, b: Wide| ((a * b) * rest).stored();
    let (xy, xz, yz) = (across(x, y), across(x, z), across(y, z));
    let (sx, sy, sz) = (x * sin, y * sin, z * sin);
    let (o, i) = (floats.zero(), floats.one());
    [
        [along(x), (xy + sz).single(), (xz - sy).single(), o],
        [(xy - sz).single(), along(y), (yz + sx).single(), o],
        [(xz + sy).single(), (yz - sx).single(), along(z), o],
        [o, o, o, i],
    ]
}

/// 四元数の回転の行列。
///
/// # 契約
/// - 後: 四元数の回転の行列。四元数の長さは 1 にしない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn rotation_quaternion(floats: Floats, quaternion: [Single; 4]) -> Matrix {
    let [x, y, z, w] = quaternion.map(Single::wide);
    let (x2, y2, z2) = ((x + x).stored(), (y + y).stored(), (z + z).stored());
    let (xx, yy, zz) = ((x2 * x).stored(), (y2 * y).stored(), (z2 * z).stored());
    let (xy, xz, yz) = ((y2 * x).stored(), (z2 * x).stored(), (z2 * y).stored());
    let (wx, wy, wz) = ((x2 * w).stored(), (y2 * w).stored(), (z2 * w).stored());
    let one = floats.one().wide();
    let (o, i) = (floats.zero(), floats.one());
    [
        [((one - yy) - zz).single(), (xy + wz).single(), (xz - wy).single(), o],
        [(xy - wz).single(), ((one - xx) - zz).single(), (yz + wx).single(), o],
        [(xz + wy).single(), (yz - wx).single(), ((one - xx) - yy).single(), o],
        [o, o, o, i],
    ]
}

/// 軸 `axis` の回りの回転の四元数。
///
/// # 契約
/// - 後: 軸の回りの回転の四元数。軸の長さは 1 にしてから使う @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn quaternion_axis(floats: Floats, axis: [Single; 3], angle: Single) -> [Single; 4] {
    let half = angle.wide() * floats.single(HALF).wide();
    let (sin, cos) = half.sin_cos(Angle::First);
    let cos = cos.single();
    let sin = sin.single();
    let [x, y, z] = normalize3(floats, axis).map(|value| (value.wide() * sin.wide()).single());
    [x, y, z, cos]
}

/// 偏揺れ `yaw` (y 軸)・縦揺れ `pitch` (x 軸)・横揺れ `roll` (z 軸) の四元数。
///
/// # 契約
/// - 後: 横揺れ・縦揺れ・偏揺れの順に回す四元数 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn quaternion_yaw_pitch_roll(yaw: Single, pitch: Single, roll: Single) -> [Single; 4] {
    let ((sy, cy), (sp, cp), (sr, cr)) = (half_angle(yaw), half_angle(pitch), half_angle(roll));
    [
        (sy * sr) * cp + (cy * cr) * sp,
        -((cy * sr) * sp) + (sy * cr) * cp,
        -((sy * cr) * sp) + (cy * sr) * cp,
        (sy * sr) * sp + (cy * cr) * cp,
    ]
}

/// 四元数の積 (`first` の後に `second` を回す)。
///
/// # 契約
/// - 後: 四元数の積 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn quaternion_multiply([x1, y1, z1, w1]: [Single; 4], [x2, y2, z2, w2]: [Single; 4]) -> [Single; 4] {
    [
        ((w2 * x1 + x2 * w1) + y2 * z1) + -z2 * y1,
        ((w2 * y1 + -x2 * z1) + y2 * w1) + z2 * x1,
        ((w2 * z1 + x2 * y1) + -y2 * x1) + z2 * w1,
        ((w2 * w1 + -x2 * x1) + -y2 * y1) + -z2 * z1,
    ]
}

/// 四元数の逆。
///
/// # 契約
/// - 後: 共役を長さの二乗で割った四元数 @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn quaternion_inverse([x, y, z, w]: [Single; 4]) -> [Single; 4] {
    let square = (z * z + x * x) + (w * w + y * y);
    let near = square.reciprocal();
    let scale = (near + near) - (near * square) * near;
    [-x, -y, -z, w].map(|value| scale * value)
}

#[cfg(test)]
mod tests;

mod stretch;

pub use stretch::{Planar, Stretch, Turn, stretched, turned};
