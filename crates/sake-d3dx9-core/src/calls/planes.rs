//! 色と平面と四元数の関数。

use sake_winapi::args::SingleBits;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Math, Target};
use crate::plane;
use crate::rotation;
use crate::vector;

/// D3DXColorAdjustContrast。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 色の対比を変えた色を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn color_contrast(mut math: Math<'_>, (out, color, contrast): (Va, Va, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let color = out.read(&mut math.guest, color)?;
    math.compute(out, |floats| plane::contrast(floats.singles(color), floats.single(contrast.0)))
}

/// D3DXColorAdjustSaturation。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 色の彩度を変えた色を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn color_saturation(mut math: Math<'_>, (out, color, saturation): (Va, Va, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let color = out.read(&mut math.guest, color)?;
    math.compute(out, |floats| plane::saturate(floats.singles(color), floats.single(saturation.0)))
}

/// D3DXPlaneFromPointNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 点を通り法線の向きの平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn plane_from_point_normal(mut math: Math<'_>, (out, point, normal): (Va, Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let point = out.read_alone(&mut math.guest, point)?;
    let normal = out.read(&mut math.guest, normal)?;
    math.compute(out, |floats| plane::from_point_normal(floats.singles(point), floats.singles(normal)))
}

/// D3DXPlaneFromPoints。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 三点を通る平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn plane_from_points(mut math: Math<'_>, (out, first, second, third): (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let first = out.read(&mut math.guest, first)?;
    let second = out.read(&mut math.guest, second)?;
    let third = out.read(&mut math.guest, third)?;
    math.compute(out, |floats| plane::from_points(floats.singles(first), floats.singles(second), floats.singles(third)))
}

/// D3DXPlaneIntersectLine。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 平面と直線の交点を答えの場所へ書き、その番地。平行か NaN なら何も書かず 0。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn plane_intersect_line(mut math: Math<'_>, (out, plane, from, to): (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let (plane, from, to) = (out.read(&mut math.guest, plane)?, out.read(&mut math.guest, from)?, out.read(&mut math.guest, to)?);
    let floats = math.floats()?;
    let left = plane::left_lanes(floats.singles(math.upper_lanes()?));
    math.settle(left)?;
    match plane::intersect_line(floats.singles(plane), floats.singles(from), floats.singles(to)) {
        Ok(point) => math.answer(out, point),
        Err(raised) => {
            math.settle(raised)?;
            Ok(Answer::new(0))
        }
    }
}

/// D3DXPlaneNormalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 法線の長さを 1 にした平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn plane_normalize(mut math: Math<'_>, (out, plane): (Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let plane = out.read(&mut math.guest, plane)?;
    math.compute(out, |floats| plane::normalize(floats, floats.singles(plane)))
}

/// D3DXQuaternionInverse。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 四元数の逆を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn quaternion_inverse(mut math: Math<'_>, (out, quaternion): (Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let quaternion = out.read(&mut math.guest, quaternion)?;
    math.compute(out, |floats| rotation::quaternion_inverse(floats.singles(quaternion)))
}

/// D3DXQuaternionMultiply。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 二つの四元数の積を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn quaternion_multiply(mut math: Math<'_>, (out, first, second): (Va, Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let first = out.read(&mut math.guest, first)?;
    let second = out.read(&mut math.guest, second)?;
    math.compute(out, |floats| rotation::quaternion_multiply(floats.singles(first), floats.singles(second)))
}

/// D3DXQuaternionNormalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にした四元数を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn quaternion_normalize(mut math: Math<'_>, (out, quaternion): (Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let quaternion = out.read(&mut math.guest, quaternion)?;
    math.compute(out, |floats| vector::normalize4(floats.singles(quaternion)))
}

/// D3DXQuaternionRotationAxis。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 軸の回りの回転の四元数を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn quaternion_rotation_axis(mut math: Math<'_>, (out, axis, angle): (Va, Va, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let axis = out.read(&mut math.guest, axis)?;
    math.compute(out, |floats| rotation::quaternion_axis(floats, floats.singles(axis), floats.single(angle.0)))
}

/// D3DXQuaternionRotationYawPitchRoll。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 偏揺れ・縦揺れ・横揺れの回転の四元数を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn quaternion_yaw_pitch_roll(mut math: Math<'_>, (out, yaw, pitch, roll): (Va, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| rotation::quaternion_yaw_pitch_roll(floats.single(yaw.0), floats.single(pitch.0), floats.single(roll.0)))
}
