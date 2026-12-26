//! ベクトル・平面・四元数・色の関数の処理。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{DataLength, SingleBits};
use crate::d3dx9::cases::D3dx9Case;
use sake::win::ctx::Ctx;
use crate::d3dx9::{D3dx9, needs};

pub use sake_float::{Floats, Single};
pub use sake::win::float::thread;
use sake_d3dx9_core::matrix;
use sake_d3dx9_core::plane;
use sake_d3dx9_core::projection::{self, Irreversible, Placed, Viewport, ViewportWords};
use sake_d3dx9_core::rotation;
use super::super::target::Target;
use sake_d3dx9_core::vector::{self, Route};
use super::{answer, compute, guest, transform_each};

/// D3DXColorAdjustContrast。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 色の対比を変えた色を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, SingleBits)) -> Result<Reply, End>)]
pub(super) fn color_contrast(ctx: &mut Ctx<'_, '_, D3dx9>, (out, color, contrast): (Va, Va, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXColorAdjustContrast", out);
    let color = guest!(out.read(ctx, color));
    compute(ctx, out, |floats| plane::contrast(floats.singles(color), floats.single(contrast.0)))
}

/// D3DXColorAdjustSaturation。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 色の彩度を変えた色を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, SingleBits)) -> Result<Reply, End>)]
pub(super) fn color_saturation(ctx: &mut Ctx<'_, '_, D3dx9>, (out, color, saturation): (Va, Va, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXColorAdjustSaturation", out);
    let color = guest!(out.read(ctx, color));
    compute(ctx, out, |floats| plane::saturate(floats.singles(color), floats.single(saturation.0)))
}

/// D3DXPlaneFromPointNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 点を通り法線の向きの平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn plane_from_point_normal(ctx: &mut Ctx<'_, '_, D3dx9>, (out, point, normal): (Va, Va, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn plane_from_points(ctx: &mut Ctx<'_, '_, D3dx9>, (out, first, second, third): (Va, Va, Va, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn plane_intersect_line(ctx: &mut Ctx<'_, '_, D3dx9>, (out, plane, from, to): (Va, Va, Va, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn plane_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, plane): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneNormalize", out);
    let plane = guest!(out.read(ctx, plane));
    compute(ctx, out, |floats| plane::normalize(floats, floats.singles(plane)))
}

/// D3DXPlaneTransform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn plane_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, plane, matrix): (Va, Va, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn plane_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<4, 4>(ctx, "D3DXPlaneTransformArray", args, vector::transform4)
}

/// D3DXQuaternionInverse。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 四元数の逆を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn quaternion_inverse(ctx: &mut Ctx<'_, '_, D3dx9>, (out, quaternion): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionInverse", out);
    let quaternion = guest!(out.read(ctx, quaternion));
    compute(ctx, out, |floats| rotation::quaternion_inverse(floats.singles(quaternion)))
}

/// D3DXQuaternionMultiply。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 二つの四元数の積を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn quaternion_multiply(ctx: &mut Ctx<'_, '_, D3dx9>, (out, first, second): (Va, Va, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn quaternion_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, quaternion): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionNormalize", out);
    let quaternion = guest!(out.read(ctx, quaternion));
    compute(ctx, out, |floats| vector::normalize4(floats.singles(quaternion)))
}

/// D3DXQuaternionRotationAxis。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 軸の回りの回転の四元数を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, SingleBits)) -> Result<Reply, End>)]
pub(super) fn quaternion_rotation_axis(ctx: &mut Ctx<'_, '_, D3dx9>, (out, axis, angle): (Va, Va, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionRotationAxis", out);
    let axis = guest!(out.read(ctx, axis));
    compute(ctx, out, |floats| rotation::quaternion_axis(floats, floats.singles(axis), floats.single(angle.0)))
}

/// D3DXQuaternionRotationYawPitchRoll。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 偏揺れ・縦揺れ・横揺れの回転の四元数を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn quaternion_yaw_pitch_roll(ctx: &mut Ctx<'_, '_, D3dx9>, (out, yaw, pitch, roll): (Va, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionRotationYawPitchRoll", out);
    compute(ctx, out, |floats| rotation::quaternion_yaw_pitch_roll(floats.single(yaw.0), floats.single(pitch.0), floats.single(roll.0)))
}

/// D3DXVec2Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec2_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2Normalize", out);
    let vector = guest!(out.read(ctx, vector));
    compute(ctx, out, |floats| vector::normalize2(floats, floats.singles(vector)))
}

/// D3DXVec2Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した点の四成分を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec2_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2Transform", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform2(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec2TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec2_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<2, 4>(ctx, "D3DXVec2TransformArray", args, vector::transform2)
}

/// D3DXVec2TransformCoord。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換して w で割った点を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec2_transform_coord(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2TransformCoord", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::coord2(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec2TransformCoordArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点 (w で割る)を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec2_transform_coord_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<2, 2>(ctx, "D3DXVec2TransformCoordArray", args, vector::coord2)
}

/// D3DXVec2TransformNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した向きを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec2_transform_normal(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2TransformNormal", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::normal2(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec2TransformNormalArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの向きを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec2_transform_normal_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<2, 2>(ctx, "D3DXVec2TransformNormalArray", args, vector::normal2)
}

/// D3DXVec3Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3Normalize", out);
    let vector = guest!(out.read(ctx, vector));
    compute(ctx, out, |floats| vector::normalize3(floats, floats.singles(vector)))
}

/// 点を射影するか戻す規則。
type ThroughScene = fn(Floats, [Single; 3], Option<Viewport>, [Option<Placed>; 3]) -> Result<[Single; 3], Irreversible>;

/// 画面 `viewport` と行列 (NULL なら無い) を読み、点を `rule` で写して書く。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、戻せない射影 ([`D3dx9Case::SingularUnproject`]) なら `End`
/// - 後: `rule` の答えの語を書き、答えは `out`。NULL の画面と行列は無いものとする @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 旗を残した後で、答えを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (Va, Va, Va, Va, Va, Va), ThroughScene) -> Result<Reply, End>)]
pub(super) fn through_scene(
    ctx: &mut Ctx<'_, '_, D3dx9>,
    api: &'static str,
    (out, point, viewport, projection, view, world): (Va, Va, Va, Va, Va, Va),
    rule: ThroughScene,
) -> Result<Reply, End> {
    let out = Target::new(api, out);
    let [first, second, third] = [world, view, projection].map(Route::of);
    let (viewport, projection) = (guest!(out.read_alone_or_none(ctx, viewport)), guest!(out.read_or_none(ctx, projection)));
    let (view, world) = (guest!(out.read_or_none(ctx, view)), guest!(out.read_or_none(ctx, world)));
    let point = guest!(out.read(ctx, point));
    let floats = needs::floats(ctx, api)?;
    let matrices = [(world, first), (view, second), (projection, third)]
        .map(|(words, route)| words.map(|words| Placed { matrix: matrix::read(floats, words), route }));
    match rule(floats, floats.singles(point), viewport.map(|[left, top, width, height, near, far]| Viewport::read(floats, ViewportWords { left, top, width, height, near, far })), matrices) {
        Ok(moved) => answer(ctx, out, moved),
        Err(Irreversible) => Err(unsupported(api, D3dx9Case::SingularUnproject)),
    }
}

/// D3DXVec3Project。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 点を世界・視点・射影の行列で変換し、ビューポートの画面の座標にして書き、答えの番地。NULL の行列とビューポートは無いものとする。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_project(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    through_scene(ctx, "D3DXVec3Project", args, |floats, point, viewport, matrices| Ok(projection::project(floats, point, viewport, matrices)))
}

/// D3DXVec3Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した点の四成分を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3Transform", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform3(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec3TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec3_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<3, 4>(ctx, "D3DXVec3TransformArray", args, vector::transform3)
}

/// D3DXVec3TransformCoord。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換して w で割った点を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_transform_coord(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3TransformCoord", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::coord3(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec3TransformCoordArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点 (w で割る)を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec3_transform_coord_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<3, 3>(ctx, "D3DXVec3TransformCoordArray", args, vector::coord3)
}

/// D3DXVec3TransformNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した向きを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_transform_normal(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3TransformNormal", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::normal3(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec3TransformNormalArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの向きを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec3_transform_normal_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<3, 3>(ctx, "D3DXVec3TransformNormalArray", args, vector::normal3)
}

/// D3DXVec3Unproject。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外と、一つだけの行列が逆にできない使い方 ([`D3dx9Case::SingularUnproject`])、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら `End`。入力か答えに触れられなければ access violation
/// - 後: 画面の座標をビューポートと世界・視点・射影の行列で元の座標に戻して書き、答えの番地。NULL の行列とビューポートは無いものとする。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_unproject(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    through_scene(ctx, "D3DXVec3Unproject", args, projection::unproject)
}

/// D3DXVec4Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec4_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec4Normalize", out);
    let vector = guest!(out.read(ctx, vector));
    compute(ctx, out, |floats| vector::normalize4(floats.singles(vector)))
}

/// D3DXVec4Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換したベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec4_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec4Transform", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform4(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec4TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとのベクトルを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec4_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<4, 4>(ctx, "D3DXVec4TransformArray", args, vector::transform4)
}
