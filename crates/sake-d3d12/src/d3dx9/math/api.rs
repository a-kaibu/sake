//! d3dx9 の計算の関数の表。ゲストの引数を読み、[`super`] の純粋な規則で計算して、答えを書く。

mod matrices;
pub(in crate::d3dx9) mod stack;
mod vectors;

use sake_d3dx9_core::address::Stride;
use self::matrices::{
    look_at_left, look_at_right, matrix_affine2d, matrix_determinant, matrix_inverse, matrix_multiply,
    matrix_multiply_transpose, matrix_rotation_axis, matrix_rotation_quaternion, matrix_rotation_x, matrix_rotation_y,
    matrix_rotation_z, matrix_scaling, matrix_transformation2d, matrix_translation, matrix_transpose,
    matrix_yaw_pitch_roll, parallel_left, parallel_off_center_left, parallel_off_center_right, parallel_right,
    perspective_fov_left, perspective_fov_right, perspective_left, perspective_off_center_left,
    perspective_off_center_right, perspective_right,
};
use self::vectors::{
    color_contrast, color_saturation, plane_from_point_normal, plane_from_points, plane_intersect_line, plane_normalize,
    plane_transform, plane_transform_array, quaternion_inverse, quaternion_multiply, quaternion_normalize,
    quaternion_rotation_axis, quaternion_yaw_pitch_roll, vec2_normalize, vec2_transform, vec2_transform_array,
    vec2_transform_coord, vec2_transform_coord_array, vec2_transform_normal, vec2_transform_normal_array,
    vec3_normalize, vec3_project, vec3_transform, vec3_transform_array, vec3_transform_coord,
    vec3_transform_coord_array, vec3_transform_normal, vec3_transform_normal_array, vec3_unproject, vec4_normalize,
    vec4_transform, vec4_transform_array,
};

use sake::end::End;
use sake::guest::Va;
use sake::win::args::DataLength;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use crate::d3dx9::cases::D3dx9Case;
use sake::win::ctx::Ctx;
use crate::d3dx9::{D3dx9, needs};

pub use sake_float::{Floats, Raised, Single};
pub use sake::win::float::thread;
use sake_d3dx9_core::matrix::{self, Matrix};
use sake_d3dx9_core::vector::{self, Route};
use super::target::Target;
use sake_d3dx9_core::layout::{Arrays, laid_apart};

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

use guest;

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
    thread::settle(ctx, Raised::of(&values))?;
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
    Ok(Reply::after(store(ctx, out.at(), values)?, Reply::Return(out.at().get())))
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
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (Va, DataLength, Va, DataLength, Va, DataLength), fn([Single; I], &Matrix, Route) -> [Single; O],) -> Result<Reply, End>)]
fn transform_each<const I: usize, const O: usize>(
    ctx: &mut Ctx<'_, '_, D3dx9>,
    api: &'static str,
    (out, out_step, input, in_step, matrix, count): (Va, DataLength, Va, DataLength, Va, DataLength),
    rule: fn([Single; I], &Matrix, Route) -> [Single; O],
) -> Result<Reply, End> {
    let alone = Route::of(matrix);
    let words = guest!(ctx.read_or_raise(matrix));
    if !laid_apart::<I, O>(Arrays { out, out_step: out_step.0, input, in_step: in_step.0 }, count.0) {
        return Err(unsupported(api, D3dx9Case::OverlappedOut));
    }
    let floats = needs::floats(ctx, api)?;
    let matrix = matrix::read(floats, words);
    let bulk = vector::bulk(count.0);
    for index in 0..count.0 {
        let from = Va::new(Stride { base: input.get(), step: in_step.0 }.at(index));
        let to = Va::new(Stride { base: out.get(), step: out_step.0 }.at(index));
        let element: [u32; I] = guest!(ctx.read_or_raise(from));
        let moved = rule(floats.singles(element), &matrix, if index < bulk { Route::Bulk } else { alone });
        if let Err(reply) = store(ctx, to, moved)? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(out.get()))
}
