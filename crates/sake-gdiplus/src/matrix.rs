//! GDI+ の行列 (GpMatrix) の 21 個の関数。
//!
//! 処理は [`sake_gdiplus_core::matrix::calls`]、計算は [`sake_gdiplus_rules::matrix`] にある。ここは表の行と、実行の文脈から状態を借りる関数だけを持つ。
//! 起きていないことを確かめるのは新しく作る四つの形 (GdipCreateMatrix・2・3・3I) だけで、終了は全ての行列を消す (残ったポインタを使うと
//! Windows では落ちる)。どの関数も最後のエラーを変えない (guest/gdipmat.golden)。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::matrix::calls;

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::matrix::Arithmetic;

/// 行列の関数が借りる状態。
fn matrices<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let arithmetic = if ctx.view().is_wide() { Arithmetic::Lowered } else { Arithmetic::Nearest };
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, matrices) = gdiplus.objects.matrix_shelf();
    calls::State { running, made, matrices, guest: Guest::new(env, process), arithmetic }
}

/// 行列の関数。
pub static APIS: [Api; 21] = [
    api!(Gdiplus, "GdipCloneMatrix", pure(matrices) calls::clone_matrix),
    api!(Gdiplus, "GdipCreateMatrix", pure(matrices) calls::create_matrix),
    api!(Gdiplus, "GdipCreateMatrix2", pure(matrices) calls::create_matrix2),
    api!(Gdiplus, "GdipCreateMatrix3", pure(matrices) calls::create_matrix3),
    api!(Gdiplus, "GdipCreateMatrix3I", pure(matrices) calls::create_matrix3i),
    api!(Gdiplus, "GdipDeleteMatrix", pure(matrices) calls::delete_matrix),
    api!(Gdiplus, "GdipGetMatrixElements", pure(matrices) calls::get_matrix_elements),
    api!(Gdiplus, "GdipInvertMatrix", pure(matrices) calls::invert_matrix),
    api!(Gdiplus, "GdipIsMatrixEqual", pure(matrices) calls::is_matrix_equal),
    api!(Gdiplus, "GdipIsMatrixIdentity", pure(matrices) calls::is_matrix_identity),
    api!(Gdiplus, "GdipIsMatrixInvertible", pure(matrices) calls::is_matrix_invertible),
    api!(Gdiplus, "GdipMultiplyMatrix", pure(matrices) calls::multiply_matrix),
    api!(Gdiplus, "GdipRotateMatrix", narrow pure(matrices) calls::rotate_matrix),
    api!(Gdiplus, "GdipScaleMatrix", pure(matrices) calls::scale_matrix),
    api!(Gdiplus, "GdipSetMatrixElements", pure(matrices) calls::set_matrix_elements),
    api!(Gdiplus, "GdipShearMatrix", pure(matrices) calls::shear_matrix),
    api!(Gdiplus, "GdipTransformMatrixPoints", pure(matrices) calls::transform_matrix_points),
    api!(Gdiplus, "GdipTransformMatrixPointsI", pure(matrices) calls::transform_matrix_points_i),
    api!(Gdiplus, "GdipTranslateMatrix", pure(matrices) calls::translate_matrix),
    api!(Gdiplus, "GdipVectorTransformMatrixPoints", pure(matrices) calls::vector_transform_matrix_points),
    api!(Gdiplus, "GdipVectorTransformMatrixPointsI", pure(matrices) calls::vector_transform_matrix_points_i),
];
