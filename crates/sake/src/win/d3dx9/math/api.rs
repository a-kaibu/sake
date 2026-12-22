//! d3dx9 の計算の関数の表。ゲストの引数を読み、[`super`] の純粋な規則で計算して、答えを書く。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::D3dx9Case;
use crate::win::ctx::Ctx;
use crate::win::d3dx9::{D3dx9, needs};

use super::float::{Floats, Raised, Single};
use super::matrix::{self, Inverse, Matrix};
use super::projection::{self, Depth, Hand, Irreversible, Placed, Span, Viewport};
use super::rotation::{self, Planar, Turn};
use super::vector::{self, Route};
use super::plane;
use super::target::{Target, laid_apart};

/// 実装している計算の関数。
pub static APIS: [Api; 59] = [
    api!(D3dx9, "D3DXColorAdjustContrast", color_contrast),
    api!(D3dx9, "D3DXColorAdjustSaturation", color_saturation),
    api!(D3dx9, "D3DXMatrixAffineTransformation2D", matrix_affine2d),
    api!(D3dx9, "D3DXMatrixDeterminant", matrix_determinant),
    api!(D3dx9, "D3DXMatrixInverse", matrix_inverse),
    api!(D3dx9, "D3DXMatrixLookAtLH", look_at_left),
    api!(D3dx9, "D3DXMatrixLookAtRH", look_at_right),
    api!(D3dx9, "D3DXMatrixMultiply", matrix_multiply),
    api!(D3dx9, "D3DXMatrixMultiplyTranspose", matrix_multiply_transpose),
    api!(D3dx9, "D3DXMatrixOrthoLH", parallel_left),
    api!(D3dx9, "D3DXMatrixOrthoOffCenterLH", parallel_off_center_left),
    api!(D3dx9, "D3DXMatrixOrthoOffCenterRH", parallel_off_center_right),
    api!(D3dx9, "D3DXMatrixOrthoRH", parallel_right),
    api!(D3dx9, "D3DXMatrixPerspectiveFovLH", perspective_fov_left),
    api!(D3dx9, "D3DXMatrixPerspectiveFovRH", perspective_fov_right),
    api!(D3dx9, "D3DXMatrixPerspectiveLH", perspective_left),
    api!(D3dx9, "D3DXMatrixPerspectiveOffCenterLH", perspective_off_center_left),
    api!(D3dx9, "D3DXMatrixPerspectiveOffCenterRH", perspective_off_center_right),
    api!(D3dx9, "D3DXMatrixPerspectiveRH", perspective_right),
    api!(D3dx9, "D3DXMatrixRotationAxis", matrix_rotation_axis),
    api!(D3dx9, "D3DXMatrixRotationQuaternion", matrix_rotation_quaternion),
    api!(D3dx9, "D3DXMatrixRotationX", matrix_rotation_x),
    api!(D3dx9, "D3DXMatrixRotationY", matrix_rotation_y),
    api!(D3dx9, "D3DXMatrixRotationYawPitchRoll", matrix_yaw_pitch_roll),
    api!(D3dx9, "D3DXMatrixRotationZ", matrix_rotation_z),
    api!(D3dx9, "D3DXMatrixScaling", matrix_scaling),
    api!(D3dx9, "D3DXMatrixTransformation2D", matrix_transformation2d),
    api!(D3dx9, "D3DXMatrixTranslation", matrix_translation),
    api!(D3dx9, "D3DXMatrixTranspose", matrix_transpose),
    api!(D3dx9, "D3DXPlaneFromPointNormal", plane_from_point_normal),
    api!(D3dx9, "D3DXPlaneFromPoints", plane_from_points),
    api!(D3dx9, "D3DXPlaneIntersectLine", plane_intersect_line),
    api!(D3dx9, "D3DXPlaneNormalize", plane_normalize),
    api!(D3dx9, "D3DXPlaneTransform", plane_transform),
    api!(D3dx9, "D3DXPlaneTransformArray", plane_transform_array),
    api!(D3dx9, "D3DXQuaternionInverse", quaternion_inverse),
    api!(D3dx9, "D3DXQuaternionMultiply", quaternion_multiply),
    api!(D3dx9, "D3DXQuaternionNormalize", quaternion_normalize),
    api!(D3dx9, "D3DXQuaternionRotationAxis", quaternion_rotation_axis),
    api!(D3dx9, "D3DXQuaternionRotationYawPitchRoll", quaternion_yaw_pitch_roll),
    api!(D3dx9, "D3DXVec2Normalize", vec2_normalize),
    api!(D3dx9, "D3DXVec2Transform", vec2_transform),
    api!(D3dx9, "D3DXVec2TransformArray", vec2_transform_array),
    api!(D3dx9, "D3DXVec2TransformCoord", vec2_transform_coord),
    api!(D3dx9, "D3DXVec2TransformCoordArray", vec2_transform_coord_array),
    api!(D3dx9, "D3DXVec2TransformNormal", vec2_transform_normal),
    api!(D3dx9, "D3DXVec2TransformNormalArray", vec2_transform_normal_array),
    api!(D3dx9, "D3DXVec3Normalize", vec3_normalize),
    api!(D3dx9, "D3DXVec3Project", vec3_project),
    api!(D3dx9, "D3DXVec3Transform", vec3_transform),
    api!(D3dx9, "D3DXVec3TransformArray", vec3_transform_array),
    api!(D3dx9, "D3DXVec3TransformCoord", vec3_transform_coord),
    api!(D3dx9, "D3DXVec3TransformCoordArray", vec3_transform_coord_array),
    api!(D3dx9, "D3DXVec3TransformNormal", vec3_transform_normal),
    api!(D3dx9, "D3DXVec3TransformNormalArray", vec3_transform_normal_array),
    api!(D3dx9, "D3DXVec3Unproject", vec3_unproject),
    api!(D3dx9, "D3DXVec4Normalize", vec4_normalize),
    api!(D3dx9, "D3DXVec4Transform", vec4_transform),
    api!(D3dx9, "D3DXVec4TransformArray", vec4_transform_array),
];

/// 読めた語の並び。触れられなければ、その access violation を答えにして処理の関数から戻る。
macro_rules! guest {
    ($read:expr) => {
        match $read? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        }
    };
}

/// 計算が起こした例外の旗を残し、答え `values` を番地 `out` へ書く。
///
/// # 契約
/// - 拒む: 答えに触れられなければ access violation、スレッドの状態が無ければ `End`
/// - 後: 旗を足し、答えの語を `out` から並べて書いた @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 旗を残した後で、答えを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Va, [Single; N]) -> Result<Result<(), Reply>, End>)]
fn store<const N: usize>(ctx: &mut Ctx<'_, '_, D3dx9>, out: Va, values: [Single; N]) -> Result<Result<(), Reply>, End> {
    needs::settle(ctx, Raised::of(&values))?;
    ctx.write_or_raise(out, values.map(|value| value.bits().to_le_bytes()).as_flattened())
}

/// 答え `values` を場所 `out` へ書き ([`store`])、その番地を返す答え。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 答えの語を書き、答えは `out` の番地 @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 旗を残した後で、答えを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Target<N>, [Single; N]) -> Result<Reply, End>)]
fn answer<const N: usize>(ctx: &mut Ctx<'_, '_, D3dx9>, out: Target<N>, values: [Single; N]) -> Result<Reply, End> {
    Ok(store(ctx, out.at(), values)?.err().unwrap_or(Reply::Return(out.at().get())))
}

/// 呼んだスレッドの計算の環境で `rule` を計算し、答えを場所 `out` へ書く。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`
/// - 後: `rule` の答えの語を書き、答えは `out` の番地 @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 旗を残した後で、答えを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
#[flux_rs::spec(fn<F>(&mut Ctx<D3dx9>, Target<N>, F) -> Result<Reply, End>)]
fn compute<F: FnOnce(Floats) -> [Single; N], const N: usize>(ctx: &mut Ctx<'_, '_, D3dx9>, out: Target<N>, rule: F) -> Result<Reply, End> {
    let floats = needs::floats(ctx, out.api())?;
    answer(ctx, out, rule(floats))
}

/// 並びの要素を一つずつ `rule` で変換する。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`
/// - 後: `count` 個の要素を前から順に変換して書き、答えは答えの並びの番地。長い並びは先頭をまとめて計算する順で変換する @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素の答えを書いた後で止まる
///
/// 篩型で絞らない: 番地・幅・個数はどの値でも (番地は 32 ビットで回り、触れられなければ access violation)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (Va, u32, Va, u32, Va, u32), fn([Single; I], &Matrix, Route) -> [Single; O],) -> Result<Reply, End>)]
fn transform_each<const I: usize, const O: usize>(
    ctx: &mut Ctx<'_, '_, D3dx9>,
    api: &'static str,
    (out, out_step, input, in_step, matrix, count): (Va, u32, Va, u32, Va, u32),
    rule: fn([Single; I], &Matrix, Route) -> [Single; O],
) -> Result<Reply, End> {
    let alone = Route::of(matrix);
    let words = guest!(ctx.read_or_raise(matrix));
    if !laid_apart::<I, O>((out, out_step, input, in_step), count) {
        return Err(unsupported(api, D3dx9Case::OverlappedOut));
    }
    let floats = needs::floats(ctx, api)?;
    let matrix = matrix::read(floats, words);
    let bulk = vector::bulk(count);
    for index in 0..count {
        let from = Va::new(input.get().wrapping_add(index.wrapping_mul(in_step)));
        let to = Va::new(out.get().wrapping_add(index.wrapping_mul(out_step)));
        let element: [u32; I] = guest!(ctx.read_or_raise(from));
        let moved = rule(floats.singles(element), &matrix, if index < bulk { Route::Bulk } else { alone });
        if let Err(reply) = store(ctx, to, moved)? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(out.get()))
}

/// D3DXColorAdjustContrast。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 色の対比を変えた色を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, u32)) -> Result<Reply, End>)]
fn color_contrast(ctx: &mut Ctx<'_, '_, D3dx9>, (out, color, contrast): (Va, Va, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXColorAdjustContrast", out);
    let color = guest!(out.read(ctx, color));
    compute(ctx, out, |floats| plane::contrast(floats.singles(color), floats.single(contrast)))
}

/// D3DXColorAdjustSaturation。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 色の彩度を変えた色を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, u32)) -> Result<Reply, End>)]
fn color_saturation(ctx: &mut Ctx<'_, '_, D3dx9>, (out, color, saturation): (Va, Va, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXColorAdjustSaturation", out);
    let color = guest!(out.read(ctx, color));
    compute(ctx, out, |floats| plane::saturate(floats.singles(color), floats.single(saturation)))
}

/// 二次元の変換の後半の引数。
///
/// # 契約
/// - 後: 同じ値の、回転の中心・角・平行移動 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットはどの値でも (載せるだけ)
#[flux_rs::spec(fn(Floats, Option<[u32; 2]>, u32, Option<[u32; 2]>) -> Turn)]
fn turn(floats: Floats, center: Option<[u32; 2]>, angle: u32, shift: Option<[u32; 2]>) -> Turn {
    Turn { center: center.map(|words| floats.singles(words)), angle: floats.single(angle), shift: shift.map(|words| floats.singles(words)) }
}

/// D3DXMatrixAffineTransformation2D。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 倍率 (x と y に同じ)・回転の中心・角・平行移動を順に合わせた行列を書き、その番地。NULL の部分は無いものとする。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, Va, u32, Va)) -> Result<Reply, End>)]
fn matrix_affine2d(ctx: &mut Ctx<'_, '_, D3dx9>, (out, scale, center, angle, shift): (Va, u32, Va, u32, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixAffineTransformation2D", out);
    let (center, shift) = (guest!(out.read_alone_or_none(ctx, center)), guest!(out.read_alone_or_none(ctx, shift)));
    compute(ctx, out, |floats| {
        let start = matrix::scaling(floats, floats.single(scale), floats.single(scale), floats.one());
        matrix::flat(rotation::turned(floats, start, &turn(floats, center, angle, shift), Planar::Affine))
    })
}

/// D3DXMatrixDeterminant。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力に触れられなければ access violation
/// - 後: 行列式を x87 の ST(0) に積む。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va,)) -> Result<Reply, End>)]
fn matrix_determinant(ctx: &mut Ctx<'_, '_, D3dx9>, (matrix,): (Va,)) -> Result<Reply, End> {
    let matrix = guest!(ctx.read_or_raise(matrix));
    let floats = needs::floats(ctx, "D3DXMatrixDeterminant")?;
    let determinant = matrix::determinant(matrix::read(floats, matrix));
    needs::settle(ctx, Raised::of(&[determinant]))?;
    needs::push_single(ctx, determinant.bits())?;
    Ok(Reply::Return(0))
}

/// D3DXMatrixInverse。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 逆行列を答えの場所へ、行列式を (出力先が NULL でなければ) 書き、答えの番地。行列式が 0 か NaN なら何も書かず 0。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn matrix_inverse(ctx: &mut Ctx<'_, '_, D3dx9>, (out, determinant, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixInverse", out);
    let matrix = guest!(out.read(ctx, matrix));
    let floats = needs::floats(ctx, "D3DXMatrixInverse")?;
    let Inverse { matrix: inverse, determinant: value } = matrix::inverse(matrix::read(floats, matrix));
    let Some(inverse) = inverse else {
        needs::settle(ctx, Raised::of(&[value]))?;
        return Ok(Reply::Return(0));
    };
    if determinant.get() != 0 && out.covers::<1>(determinant) {
        return Err(unsupported(out.api(), D3dx9Case::OverlappedOut));
    }
    if determinant.get() != 0 && let Err(reply) = store(ctx, determinant, [value])? {
        return Ok(reply);
    }
    answer(ctx, out, matrix::flat(inverse))
}

/// D3DXMatrixLookAtLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 左手系の視点の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn look_at_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, eye, at, up): (Va, Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixLookAtLH", out);
    let eye = guest!(out.read_alone(ctx, eye));
    let at = guest!(out.read(ctx, at));
    let up = guest!(out.read(ctx, up));
    compute(ctx, out, |floats| matrix::flat(projection::look_at(floats, Hand::Left, floats.singles(eye), floats.singles(at), floats.singles(up))))
}

/// D3DXMatrixLookAtRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 右手系の視点の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn look_at_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, eye, at, up): (Va, Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixLookAtRH", out);
    let eye = guest!(out.read_alone(ctx, eye));
    let at = guest!(out.read(ctx, at));
    let up = guest!(out.read(ctx, up));
    compute(ctx, out, |floats| matrix::flat(projection::look_at(floats, Hand::Right, floats.singles(eye), floats.singles(at), floats.singles(up))))
}

/// D3DXMatrixMultiply。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 二つの行列の積を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn matrix_multiply(ctx: &mut Ctx<'_, '_, D3dx9>, (out, first, second): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixMultiply", out);
    let first = guest!(out.read(ctx, first));
    let second = guest!(out.read(ctx, second));
    compute(ctx, out, |floats| matrix::flat(matrix::multiply(&matrix::read(floats, first), &matrix::read(floats, second))))
}

/// D3DXMatrixMultiplyTranspose。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 二つの行列の積を転置した行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn matrix_multiply_transpose(ctx: &mut Ctx<'_, '_, D3dx9>, (out, first, second): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixMultiplyTranspose", out);
    let first = guest!(out.read(ctx, first));
    let second = guest!(out.read(ctx, second));
    compute(ctx, out, |floats| matrix::flat(matrix::transpose(matrix::multiply(&matrix::read(floats, first), &matrix::read(floats, second)))))
}

/// D3DXMatrixOrthoLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める左手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn parallel_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, u32, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sized(floats, Hand::Left, [floats.single(width), floats.single(height)], Depth { near: floats.single(near), far: floats.single(far) })))
}

/// D3DXMatrixOrthoOffCenterLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める左手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn parallel_off_center_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoOffCenterLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sides(floats, Hand::Left, [Span { low: floats.single(left), high: floats.single(right) }, Span { low: floats.single(bottom), high: floats.single(top) }], Depth { near: floats.single(near), far: floats.single(far) })))
}

/// D3DXMatrixOrthoOffCenterRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める右手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn parallel_off_center_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoOffCenterRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sides(floats, Hand::Right, [Span { low: floats.single(left), high: floats.single(right) }, Span { low: floats.single(bottom), high: floats.single(top) }], Depth { near: floats.single(near), far: floats.single(far) })))
}

/// D3DXMatrixOrthoRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める右手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn parallel_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, u32, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sized(floats, Hand::Right, [floats.single(width), floats.single(height)], Depth { near: floats.single(near), far: floats.single(far) })))
}

/// D3DXMatrixPerspectiveFovLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 縦の視野の角と比で決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn perspective_fov_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, fov, aspect, near, far): (Va, u32, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveFovLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_fov(floats, Hand::Left, floats.single(fov), floats.single(aspect), Depth { near: floats.single(near), far: floats.single(far) })))
}

/// D3DXMatrixPerspectiveFovRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 縦の視野の角と比で決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn perspective_fov_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, fov, aspect, near, far): (Va, u32, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveFovRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_fov(floats, Hand::Right, floats.single(fov), floats.single(aspect), Depth { near: floats.single(near), far: floats.single(far) })))
}

/// D3DXMatrixPerspectiveLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn perspective_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, u32, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sized(floats, Hand::Left, [floats.single(width), floats.single(height)], Depth { near: floats.single(near), far: floats.single(far) })))
}

/// D3DXMatrixPerspectiveOffCenterLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn perspective_off_center_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveOffCenterLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sides(floats, Hand::Left, [Span { low: floats.single(left), high: floats.single(right) }, Span { low: floats.single(bottom), high: floats.single(top) }], Depth { near: floats.single(near), far: floats.single(far) })))
}

/// D3DXMatrixPerspectiveOffCenterRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn perspective_off_center_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveOffCenterRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sides(floats, Hand::Right, [Span { low: floats.single(left), high: floats.single(right) }, Span { low: floats.single(bottom), high: floats.single(top) }], Depth { near: floats.single(near), far: floats.single(far) })))
}

/// D3DXMatrixPerspectiveRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn perspective_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, u32, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sized(floats, Hand::Right, [floats.single(width), floats.single(height)], Depth { near: floats.single(near), far: floats.single(far) })))
}

/// D3DXMatrixRotationAxis。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, u32)) -> Result<Reply, End>)]
fn matrix_rotation_axis(ctx: &mut Ctx<'_, '_, D3dx9>, (out, axis, angle): (Va, Va, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationAxis", out);
    let axis = guest!(out.read(ctx, axis));
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_axis(floats, floats.singles(axis), floats.single(angle))))
}

/// D3DXMatrixRotationQuaternion。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 四元数の回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn matrix_rotation_quaternion(ctx: &mut Ctx<'_, '_, D3dx9>, (out, quaternion): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationQuaternion", out);
    let quaternion = guest!(out.read(ctx, quaternion));
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_quaternion(floats, floats.singles(quaternion))))
}

/// D3DXMatrixRotationX。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: x 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32)) -> Result<Reply, End>)]
fn matrix_rotation_x(ctx: &mut Ctx<'_, '_, D3dx9>, (out, angle): (Va, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationX", out);
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_x(floats, floats.single(angle))))
}

/// D3DXMatrixRotationY。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: y 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32)) -> Result<Reply, End>)]
fn matrix_rotation_y(ctx: &mut Ctx<'_, '_, D3dx9>, (out, angle): (Va, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationY", out);
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_y(floats, floats.single(angle))))
}

/// D3DXMatrixRotationYawPitchRoll。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 偏揺れ・縦揺れ・横揺れの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32)) -> Result<Reply, End>)]
fn matrix_yaw_pitch_roll(ctx: &mut Ctx<'_, '_, D3dx9>, (out, yaw, pitch, roll): (Va, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationYawPitchRoll", out);
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_quaternion(floats, rotation::quaternion_yaw_pitch_roll(floats.single(yaw).copied(), floats.single(pitch).copied(), floats.single(roll).copied()))))
}

/// D3DXMatrixRotationZ。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: z 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32)) -> Result<Reply, End>)]
fn matrix_rotation_z(ctx: &mut Ctx<'_, '_, D3dx9>, (out, angle): (Va, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationZ", out);
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_z(floats, floats.single(angle))))
}

/// D3DXMatrixScaling。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 拡大の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32)) -> Result<Reply, End>)]
fn matrix_scaling(ctx: &mut Ctx<'_, '_, D3dx9>, (out, x, y, z): (Va, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixScaling", out);
    compute(ctx, out, |floats| matrix::flat(matrix::scaling(floats, floats.single(x), floats.single(y), floats.single(z))))
}

/// D3DXMatrixTransformation2D。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 拡大の中心・向き・倍率、回転の中心・角、平行移動を順に合わせた行列を書き、その番地。NULL の部分は無いものとする。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, u32, Va, Va, u32, Va)) -> Result<Reply, End>)]
fn matrix_transformation2d(ctx: &mut Ctx<'_, '_, D3dx9>, (out, stretch_center, stretch_angle, scale, center, angle, shift): (Va, Va, u32, Va, Va, u32, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixTransformation2D", out);
    let (stretch_center, scale) = (guest!(out.read_alone_or_none(ctx, stretch_center)), guest!(out.read_alone_or_none(ctx, scale)));
    let (center, shift) = (guest!(out.read_alone_or_none(ctx, center)), guest!(out.read_alone_or_none(ctx, shift)));
    compute(ctx, out, |floats| {
        let start = match scale {
            Some(scale) => rotation::stretched(floats, &rotation::Stretch {
                center: stretch_center.map(|words| floats.singles(words)),
                angle: floats.single(stretch_angle),
                scale: floats.singles(scale),
            }),
            None => matrix::identity(floats),
        };
        matrix::flat(rotation::turned(floats, start, &turn(floats, center, angle, shift), Planar::Full))
    })
}

/// D3DXMatrixTranslation。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 平行移動の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32)) -> Result<Reply, End>)]
fn matrix_translation(ctx: &mut Ctx<'_, '_, D3dx9>, (out, x, y, z): (Va, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixTranslation", out);
    compute(ctx, out, |floats| matrix::flat(matrix::translation(floats, floats.single(x), floats.single(y), floats.single(z))))
}

/// D3DXMatrixTranspose。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 転置した行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn matrix_transpose(ctx: &mut Ctx<'_, '_, D3dx9>, (out, from): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixTranspose", out);
    let words = guest!(out.read(ctx, from));
    compute(ctx, out, |floats| {
        let matrix = matrix::read(floats, words);
        matrix::flat(if from == out.at() { matrix::transpose_in_place(matrix) } else { matrix::copied(matrix::transpose(matrix)) })
    })
}

/// D3DXPlaneFromPointNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 点を通り法線の向きの平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn plane_from_point_normal(ctx: &mut Ctx<'_, '_, D3dx9>, (out, point, normal): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneFromPointNormal", out);
    let point = guest!(out.read_alone(ctx, point));
    let normal = guest!(out.read(ctx, normal));
    compute(ctx, out, |floats| plane::from_point_normal(floats.singles(point), floats.singles(normal)))
}

/// D3DXPlaneFromPoints。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 三点を通る平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn plane_from_points(ctx: &mut Ctx<'_, '_, D3dx9>, (out, first, second, third): (Va, Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneFromPoints", out);
    let first = guest!(out.read(ctx, first));
    let second = guest!(out.read(ctx, second));
    let third = guest!(out.read(ctx, third));
    compute(ctx, out, |floats| plane::from_points(floats.singles(first), floats.singles(second), floats.singles(third)))
}

/// D3DXPlaneIntersectLine。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 平面と直線の交点を答えの場所へ書き、その番地。平行か NaN なら何も書かず 0。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn plane_intersect_line(ctx: &mut Ctx<'_, '_, D3dx9>, (out, plane, from, to): (Va, Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneIntersectLine", out);
    let (plane, from, to) = (guest!(out.read(ctx, plane)), guest!(out.read(ctx, from)), guest!(out.read(ctx, to)));
    let floats = needs::floats(ctx, "D3DXPlaneIntersectLine")?;
    let left = plane::left_lanes(floats.singles(needs::upper_lanes(ctx)?));
    needs::settle(ctx, left)?;
    match plane::intersect_line(floats.singles(plane), floats.singles(from), floats.singles(to)) {
        Ok(point) => answer(ctx, out, point),
        Err(raised) => {
            needs::settle(ctx, raised)?;
            Ok(Reply::Return(0))
        }
    }
}

/// D3DXPlaneNormalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 法線の長さを 1 にした平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn plane_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, plane): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneNormalize", out);
    let plane = guest!(out.read(ctx, plane));
    compute(ctx, out, |floats| plane::normalize(floats, floats.singles(plane)))
}

/// D3DXPlaneTransform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した平面を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn plane_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, plane, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXPlaneTransform", out);
    let route = Route::of(matrix);
    let plane = guest!(out.read(ctx, plane));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform4(floats.singles(plane), &matrix::read(floats, matrix), route))
}

/// D3DXPlaneTransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの平面を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End>)]
fn plane_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End> {
    transform_each::<4, 4>(ctx, "D3DXPlaneTransformArray", args, vector::transform4)
}

/// D3DXQuaternionInverse。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 四元数の逆を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn quaternion_inverse(ctx: &mut Ctx<'_, '_, D3dx9>, (out, quaternion): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionInverse", out);
    let quaternion = guest!(out.read(ctx, quaternion));
    compute(ctx, out, |floats| rotation::quaternion_inverse(floats.singles(quaternion)))
}

/// D3DXQuaternionMultiply。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 二つの四元数の積を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn quaternion_multiply(ctx: &mut Ctx<'_, '_, D3dx9>, (out, first, second): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionMultiply", out);
    let first = guest!(out.read(ctx, first));
    let second = guest!(out.read(ctx, second));
    compute(ctx, out, |floats| rotation::quaternion_multiply(floats.singles(first), floats.singles(second)))
}

/// D3DXQuaternionNormalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にした四元数を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn quaternion_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, quaternion): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionNormalize", out);
    let quaternion = guest!(out.read(ctx, quaternion));
    compute(ctx, out, |floats| vector::normalize4(floats.singles(quaternion)))
}

/// D3DXQuaternionRotationAxis。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 軸の回りの回転の四元数を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, u32)) -> Result<Reply, End>)]
fn quaternion_rotation_axis(ctx: &mut Ctx<'_, '_, D3dx9>, (out, axis, angle): (Va, Va, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionRotationAxis", out);
    let axis = guest!(out.read(ctx, axis));
    compute(ctx, out, |floats| rotation::quaternion_axis(floats, floats.singles(axis), floats.single(angle)))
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
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, u32, u32)) -> Result<Reply, End>)]
fn quaternion_yaw_pitch_roll(ctx: &mut Ctx<'_, '_, D3dx9>, (out, yaw, pitch, roll): (Va, u32, u32, u32)) -> Result<Reply, End> {
    let out = Target::new("D3DXQuaternionRotationYawPitchRoll", out);
    compute(ctx, out, |floats| rotation::quaternion_yaw_pitch_roll(floats.single(yaw), floats.single(pitch), floats.single(roll)))
}

/// D3DXVec2Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn vec2_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2Normalize", out);
    let vector = guest!(out.read(ctx, vector));
    compute(ctx, out, |floats| vector::normalize2(floats, floats.singles(vector)))
}

/// D3DXVec2Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した点の四成分を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn vec2_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2Transform", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform2(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec2TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End>)]
fn vec2_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End> {
    transform_each::<2, 4>(ctx, "D3DXVec2TransformArray", args, vector::transform2)
}

/// D3DXVec2TransformCoord。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換して w で割った点を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn vec2_transform_coord(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2TransformCoord", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::coord2(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec2TransformCoordArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点 (w で割る)を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End>)]
fn vec2_transform_coord_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End> {
    transform_each::<2, 2>(ctx, "D3DXVec2TransformCoordArray", args, vector::coord2)
}

/// D3DXVec2TransformNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した向きを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn vec2_transform_normal(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2TransformNormal", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::normal2(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec2TransformNormalArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの向きを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End>)]
fn vec2_transform_normal_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End> {
    transform_each::<2, 2>(ctx, "D3DXVec2TransformNormalArray", args, vector::normal2)
}

/// D3DXVec3Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn vec3_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector): (Va, Va)) -> Result<Reply, End> {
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
fn through_scene(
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
    match rule(floats, floats.singles(point), viewport.map(|words| Viewport::read(floats, words)), matrices) {
        Ok(moved) => answer(ctx, out, moved),
        Err(Irreversible) => Err(unsupported(api, D3dx9Case::SingularUnproject)),
    }
}

/// D3DXVec3Project。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 点を世界・視点・射影の行列で変換し、ビューポートの画面の座標にして書き、答えの番地。NULL の行列とビューポートは無いものとする。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn vec3_project(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    through_scene(ctx, "D3DXVec3Project", args, |floats, point, viewport, matrices| Ok(projection::project(floats, point, viewport, matrices)))
}

/// D3DXVec3Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した点の四成分を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn vec3_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3Transform", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform3(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec3TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End>)]
fn vec3_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End> {
    transform_each::<3, 4>(ctx, "D3DXVec3TransformArray", args, vector::transform3)
}

/// D3DXVec3TransformCoord。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換して w で割った点を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn vec3_transform_coord(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3TransformCoord", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::coord3(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec3TransformCoordArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点 (w で割る)を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End>)]
fn vec3_transform_coord_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End> {
    transform_each::<3, 3>(ctx, "D3DXVec3TransformCoordArray", args, vector::coord3)
}

/// D3DXVec3TransformNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した向きを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn vec3_transform_normal(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3TransformNormal", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::normal3(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec3TransformNormalArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの向きを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End>)]
fn vec3_transform_normal_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End> {
    transform_each::<3, 3>(ctx, "D3DXVec3TransformNormalArray", args, vector::normal3)
}

/// D3DXVec3Unproject。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外と、一つだけの行列が逆にできない使い方 ([`D3dx9Case::SingularUnproject`]) なら `End`。入力か答えに触れられなければ access violation
/// - 後: 画面の座標をビューポートと世界・視点・射影の行列で元の座標に戻して書き、答えの番地。NULL の行列とビューポートは無いものとする。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn vec3_unproject(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    through_scene(ctx, "D3DXVec3Unproject", args, projection::unproject)
}

/// D3DXVec4Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn vec4_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec4Normalize", out);
    let vector = guest!(out.read(ctx, vector));
    compute(ctx, out, |floats| vector::normalize4(floats.singles(vector)))
}

/// D3DXVec4Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換したベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn vec4_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec4Transform", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform4(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec4TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとのベクトルを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End>)]
fn vec4_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, u32, Va, u32, Va, u32)) -> Result<Reply, End> {
    transform_each::<4, 4>(ctx, "D3DXVec4TransformArray", args, vector::transform4)
}
