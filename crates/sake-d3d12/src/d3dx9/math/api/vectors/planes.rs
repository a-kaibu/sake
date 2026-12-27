//! 色と平面とクォータニオンの関数。

use super::*;

/// D3DXColorAdjustContrast。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 色の対比を変えた色を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn color_contrast(ctx: &mut Ctx<'_, '_, D3dx9>, (out, color, contrast): (Va, Va, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXColorAdjustContrast", out);
    let color = guest!(out.read(ctx, color));
    compute(ctx, out, |floats| plane::contrast(floats.singles(color), floats.single(contrast.0)))
}

/// D3DXColorAdjustSaturation。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 色の彩度を変えた色を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn color_saturation(ctx: &mut Ctx<'_, '_, D3dx9>, (out, color, saturation): (Va, Va, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXColorAdjustSaturation", out);
    let color = guest!(out.read(ctx, color));
    compute(ctx, out, |floats| plane::saturate(floats.singles(color), floats.single(saturation.0)))
}

/// D3DXPlaneFromPointNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 点を通り法線の向きの平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn plane_from_point_normal(ctx: &mut Ctx<'_, '_, D3dx9>, (out, point, normal): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneFromPointNormal", out);
    let point = guest!(out.read_alone(ctx, point));
    let normal = guest!(out.read(ctx, normal));
    compute(ctx, out, |floats| plane::from_point_normal(floats.singles(point), floats.singles(normal)))
}

/// D3DXPlaneFromPoints。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 三点を通る平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn plane_from_points(ctx: &mut Ctx<'_, '_, D3dx9>, (out, first, second, third): (Va, Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneFromPoints", out);
    let first = guest!(out.read(ctx, first));
    let second = guest!(out.read(ctx, second));
    let third = guest!(out.read(ctx, third));
    compute(ctx, out, |floats| plane::from_points(floats.singles(first), floats.singles(second), floats.singles(third)))
}

/// D3DXPlaneIntersectLine。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 平面と直線の交点を答えの場所へ書き、その番地。平行か NaN なら何も書かず 0。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn plane_intersect_line(ctx: &mut Ctx<'_, '_, D3dx9>, (out, plane, from, to): (Va, Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneIntersectLine", out);
    let (plane, from, to) = (guest!(out.read(ctx, plane)), guest!(out.read(ctx, from)), guest!(out.read(ctx, to)));
    let floats = needs::floats(ctx, "D3DXPlaneIntersectLine")?;
    let left = plane::left_lanes(floats.singles(needs::upper_lanes(ctx)?));
    thread::settle(ctx, left)?;
    match plane::intersect_line(floats.singles(plane), floats.singles(from), floats.singles(to)) {
        Ok(point) => answer(ctx, out, point),
        Err(raised) => {
            thread::settle(ctx, raised)?;
            Ok(Reply::Return(0))
        }
    }
}

/// D3DXPlaneNormalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 法線の長さを 1 にした平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn plane_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, plane): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneNormalize", out);
    let plane = guest!(out.read(ctx, plane));
    compute(ctx, out, |floats| plane::normalize(floats, floats.singles(plane)))
}

/// D3DXPlaneTransform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn plane_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, plane, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneTransform", out);
    let route = Route::of(matrix);
    let plane = guest!(out.read(ctx, plane));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform4(floats.singles(plane), &matrix::read(floats, matrix), route))
}

/// D3DXPlaneTransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの平面を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn plane_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<4, 4>(ctx, "D3DXPlaneTransformArray", args, vector::transform4)
}

/// D3DXQuaternionInverse。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 四元数の逆を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn quaternion_inverse(ctx: &mut Ctx<'_, '_, D3dx9>, (out, quaternion): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionInverse", out);
    let quaternion = guest!(out.read(ctx, quaternion));
    compute(ctx, out, |floats| rotation::quaternion_inverse(floats.singles(quaternion)))
}

/// D3DXQuaternionMultiply。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 二つの四元数の積を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn quaternion_multiply(ctx: &mut Ctx<'_, '_, D3dx9>, (out, first, second): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionMultiply", out);
    let first = guest!(out.read(ctx, first));
    let second = guest!(out.read(ctx, second));
    compute(ctx, out, |floats| rotation::quaternion_multiply(floats.singles(first), floats.singles(second)))
}

/// D3DXQuaternionNormalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にした四元数を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn quaternion_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, quaternion): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionNormalize", out);
    let quaternion = guest!(out.read(ctx, quaternion));
    compute(ctx, out, |floats| vector::normalize4(floats.singles(quaternion)))
}

/// D3DXQuaternionRotationAxis。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 軸の回りの回転の四元数を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn quaternion_rotation_axis(ctx: &mut Ctx<'_, '_, D3dx9>, (out, axis, angle): (Va, Va, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionRotationAxis", out);
    let axis = guest!(out.read(ctx, axis));
    compute(ctx, out, |floats| rotation::quaternion_axis(floats, floats.singles(axis), floats.single(angle.0)))
}

/// D3DXQuaternionRotationYawPitchRoll。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 偏揺れ・縦揺れ・横揺れの回転の四元数を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn quaternion_yaw_pitch_roll(ctx: &mut Ctx<'_, '_, D3dx9>, (out, yaw, pitch, roll): (Va, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionRotationYawPitchRoll", out);
    compute(ctx, out, |floats| rotation::quaternion_yaw_pitch_roll(floats.single(yaw.0), floats.single(pitch.0), floats.single(roll.0)))
}
