//! d3dx9 の計算の関数の表。処理は [`sake_d3dx9_core::calls`] にある。

pub(in crate::d3dx9) mod stack;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_d3dx9_core::calls::{Math, color_contrast, color_saturation, matrix_affine2d, matrix_determinant, matrix_inverse, look_at_left, look_at_right, matrix_multiply, matrix_multiply_transpose, parallel_left, parallel_off_center_left, parallel_off_center_right, parallel_right, perspective_fov_left, perspective_fov_right, perspective_left, perspective_off_center_left, perspective_off_center_right, perspective_right, matrix_rotation_axis, matrix_rotation_quaternion, matrix_rotation_x, matrix_rotation_y, matrix_yaw_pitch_roll, matrix_rotation_z, matrix_scaling, matrix_transformation2d, matrix_translation, matrix_transpose, plane_from_point_normal, plane_from_points, plane_intersect_line, plane_normalize, quaternion_inverse, quaternion_multiply, quaternion_normalize, quaternion_rotation_axis, quaternion_yaw_pitch_roll, vec2_normalize, vec2_transform, vec2_transform_array, vec2_transform_coord, vec2_transform_coord_array, vec2_transform_normal, vec2_transform_normal_array, vec3_normalize, vec3_project, vec3_transform, vec3_transform_array, vec3_transform_coord, vec3_transform_coord_array, vec3_transform_normal, vec3_transform_normal_array, vec3_unproject, vec4_normalize, vec4_transform, vec4_transform_array};
use sake_float::{Raised, Single};
use sake::win::float::thread;
use super::super::D3dx9;

/// 呼んだスレッドの CPU の状態とゲストのメモリを貸す。
fn math<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Math<'a> {
    let (guest, cpu) = thread::with_memory(ctx);
    Math { guest, cpu }
}

/// 実装している計算の関数。
pub static APIS: [Api; 59] = [
    api!(D3dx9, "D3DXColorAdjustContrast", narrow pure(math) color_contrast),
    api!(D3dx9, "D3DXColorAdjustSaturation", narrow pure(math) color_saturation),
    api!(D3dx9, "D3DXMatrixAffineTransformation2D", narrow pure(math) matrix_affine2d),
    api!(D3dx9, "D3DXMatrixDeterminant", narrow pure(math) matrix_determinant),
    api!(D3dx9, "D3DXMatrixInverse", narrow pure(math) matrix_inverse),
    api!(D3dx9, "D3DXMatrixLookAtLH", narrow pure(math) look_at_left),
    api!(D3dx9, "D3DXMatrixLookAtRH", narrow pure(math) look_at_right),
    api!(D3dx9, "D3DXMatrixMultiply", narrow pure(math) matrix_multiply),
    api!(D3dx9, "D3DXMatrixMultiplyTranspose", narrow pure(math) matrix_multiply_transpose),
    api!(D3dx9, "D3DXMatrixOrthoLH", narrow pure(math) parallel_left),
    api!(D3dx9, "D3DXMatrixOrthoOffCenterLH", narrow pure(math) parallel_off_center_left),
    api!(D3dx9, "D3DXMatrixOrthoOffCenterRH", narrow pure(math) parallel_off_center_right),
    api!(D3dx9, "D3DXMatrixOrthoRH", narrow pure(math) parallel_right),
    api!(D3dx9, "D3DXMatrixPerspectiveFovLH", narrow pure(math) perspective_fov_left),
    api!(D3dx9, "D3DXMatrixPerspectiveFovRH", narrow pure(math) perspective_fov_right),
    api!(D3dx9, "D3DXMatrixPerspectiveLH", narrow pure(math) perspective_left),
    api!(D3dx9, "D3DXMatrixPerspectiveOffCenterLH", narrow pure(math) perspective_off_center_left),
    api!(D3dx9, "D3DXMatrixPerspectiveOffCenterRH", narrow pure(math) perspective_off_center_right),
    api!(D3dx9, "D3DXMatrixPerspectiveRH", narrow pure(math) perspective_right),
    api!(D3dx9, "D3DXMatrixRotationAxis", narrow pure(math) matrix_rotation_axis),
    api!(D3dx9, "D3DXMatrixRotationQuaternion", narrow pure(math) matrix_rotation_quaternion),
    api!(D3dx9, "D3DXMatrixRotationX", narrow pure(math) matrix_rotation_x),
    api!(D3dx9, "D3DXMatrixRotationY", narrow pure(math) matrix_rotation_y),
    api!(D3dx9, "D3DXMatrixRotationYawPitchRoll", narrow pure(math) matrix_yaw_pitch_roll),
    api!(D3dx9, "D3DXMatrixRotationZ", narrow pure(math) matrix_rotation_z),
    api!(D3dx9, "D3DXMatrixScaling", narrow pure(math) matrix_scaling),
    api!(D3dx9, "D3DXMatrixTransformation2D", narrow pure(math) matrix_transformation2d),
    api!(D3dx9, "D3DXMatrixTranslation", narrow pure(math) matrix_translation),
    api!(D3dx9, "D3DXMatrixTranspose", narrow pure(math) matrix_transpose),
    api!(D3dx9, "D3DXPlaneFromPointNormal", narrow pure(math) plane_from_point_normal),
    api!(D3dx9, "D3DXPlaneFromPoints", narrow pure(math) plane_from_points),
    api!(D3dx9, "D3DXPlaneIntersectLine", narrow pure(math) plane_intersect_line),
    api!(D3dx9, "D3DXPlaneNormalize", narrow pure(math) plane_normalize),
    api!(D3dx9, "D3DXPlaneTransform", narrow pure(math) vec4_transform),
    api!(D3dx9, "D3DXPlaneTransformArray", narrow pure(math) vec4_transform_array),
    api!(D3dx9, "D3DXQuaternionInverse", narrow pure(math) quaternion_inverse),
    api!(D3dx9, "D3DXQuaternionMultiply", narrow pure(math) quaternion_multiply),
    api!(D3dx9, "D3DXQuaternionNormalize", narrow pure(math) quaternion_normalize),
    api!(D3dx9, "D3DXQuaternionRotationAxis", narrow pure(math) quaternion_rotation_axis),
    api!(D3dx9, "D3DXQuaternionRotationYawPitchRoll", narrow pure(math) quaternion_yaw_pitch_roll),
    api!(D3dx9, "D3DXVec2Normalize", narrow pure(math) vec2_normalize),
    api!(D3dx9, "D3DXVec2Transform", narrow pure(math) vec2_transform),
    api!(D3dx9, "D3DXVec2TransformArray", narrow pure(math) vec2_transform_array),
    api!(D3dx9, "D3DXVec2TransformCoord", narrow pure(math) vec2_transform_coord),
    api!(D3dx9, "D3DXVec2TransformCoordArray", narrow pure(math) vec2_transform_coord_array),
    api!(D3dx9, "D3DXVec2TransformNormal", narrow pure(math) vec2_transform_normal),
    api!(D3dx9, "D3DXVec2TransformNormalArray", narrow pure(math) vec2_transform_normal_array),
    api!(D3dx9, "D3DXVec3Normalize", narrow pure(math) vec3_normalize),
    api!(D3dx9, "D3DXVec3Project", narrow pure(math) vec3_project),
    api!(D3dx9, "D3DXVec3Transform", narrow pure(math) vec3_transform),
    api!(D3dx9, "D3DXVec3TransformArray", narrow pure(math) vec3_transform_array),
    api!(D3dx9, "D3DXVec3TransformCoord", narrow pure(math) vec3_transform_coord),
    api!(D3dx9, "D3DXVec3TransformCoordArray", narrow pure(math) vec3_transform_coord_array),
    api!(D3dx9, "D3DXVec3TransformNormal", narrow pure(math) vec3_transform_normal),
    api!(D3dx9, "D3DXVec3TransformNormalArray", narrow pure(math) vec3_transform_normal_array),
    api!(D3dx9, "D3DXVec3Unproject", narrow pure(math) vec3_unproject),
    api!(D3dx9, "D3DXVec4Normalize", narrow pure(math) vec4_normalize),
    api!(D3dx9, "D3DXVec4Transform", narrow pure(math) vec4_transform),
    api!(D3dx9, "D3DXVec4TransformArray", narrow pure(math) vec4_transform_array),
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
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Va, [Single; N]) -> Result<Result<(), Reply>, End>)]
fn store<const N: usize>(ctx: &mut Ctx<'_, '_, D3dx9>, out: Va, values: [Single; N]) -> Result<Result<(), Reply>, End> {
    thread::settle(ctx, Raised::of(&values))?;
    ctx.write_or_raise(out, values.map(|value| value.bits().to_le_bytes()).as_flattened())
}
