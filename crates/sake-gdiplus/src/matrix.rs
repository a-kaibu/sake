//! GDI+ の行列 (GpMatrix) の 21 個の関数。
//!
//! 計算は [`sake_gdiplus_rules::matrix`] にある。ここはゲストの引数を確かめて、行列の表 ([`objects`]) とゲストのメモリを読み書きする。
//! 起きていないことを確かめるのは新しく作る四つの形 (GdipCreateMatrix・2・3・3I) だけで、終了は全ての行列を消す (残ったポインタを使うと
//! Windows では落ちる)。どの関数も最後のエラーを変えない (guest/gdipmat.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{DataLength, EnumNumber, GpMatrix};
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use crate::Gdiplus;
use crate::objects::{self, Point, held_for_output, held_object, whole};
use sake_vector::real::Real;
use crate::status::{Answer, Status};

mod create;
mod operations;

use create::{create_matrix, create_matrix2, create_matrix3, create_matrix3i, clone_matrix, delete_matrix};
use operations::{set_matrix_elements, get_matrix_elements, multiply_matrix, translate_matrix, scale_matrix, shear_matrix, rotate_matrix, invert_matrix, transform_matrix_points, transform_matrix_points_i, vector_transform_matrix_points, vector_transform_matrix_points_i, is_matrix_invertible, is_matrix_identity, is_matrix_equal};

pub(crate) use sake_gdiplus_rules::matrix::{Matrix, Order};

/// 行列の関数。
pub static APIS: [Api; 21] = [
    api!(Gdiplus, "GdipCloneMatrix", clone_matrix),
    api!(Gdiplus, "GdipCreateMatrix", create_matrix),
    api!(Gdiplus, "GdipCreateMatrix2", create_matrix2),
    api!(Gdiplus, "GdipCreateMatrix3", create_matrix3),
    api!(Gdiplus, "GdipCreateMatrix3I", create_matrix3i),
    api!(Gdiplus, "GdipDeleteMatrix", delete_matrix),
    api!(Gdiplus, "GdipGetMatrixElements", get_matrix_elements),
    api!(Gdiplus, "GdipInvertMatrix", invert_matrix),
    api!(Gdiplus, "GdipIsMatrixEqual", is_matrix_equal),
    api!(Gdiplus, "GdipIsMatrixIdentity", is_matrix_identity),
    api!(Gdiplus, "GdipIsMatrixInvertible", is_matrix_invertible),
    api!(Gdiplus, "GdipMultiplyMatrix", multiply_matrix),
    api!(Gdiplus, "GdipRotateMatrix", rotate_matrix),
    api!(Gdiplus, "GdipScaleMatrix", scale_matrix),
    api!(Gdiplus, "GdipSetMatrixElements", set_matrix_elements),
    api!(Gdiplus, "GdipShearMatrix", shear_matrix),
    api!(Gdiplus, "GdipTransformMatrixPoints", transform_matrix_points),
    api!(Gdiplus, "GdipTransformMatrixPointsI", transform_matrix_points_i),
    api!(Gdiplus, "GdipTranslateMatrix", translate_matrix),
    api!(Gdiplus, "GdipVectorTransformMatrixPoints", vector_transform_matrix_points),
    api!(Gdiplus, "GdipVectorTransformMatrixPointsI", vector_transform_matrix_points_i),
];

/// ポインタ `handle` の行列を、順の番号 `order` で `change` した行列にする。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: NULL か順が 0 でも 1 でもなければ InvalidParameter で行列は変わらない。他は変えて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdiplus>, &str, u32, u32, F) -> Result<Reply, End>)]
fn change<F: FnOnce(&Matrix, Order) -> Matrix>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, order: u32, change: F) -> Result<Reply, End> {
    match objects::held_mut::<Matrix>(ctx, api, handle)? {
        Ok(matrix) => {
            let Some(order) = Order::of(order) else { return Ok(Status::InvalidParameter.reply()) };
            *matrix = change(matrix, order);
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// REAL の点の並びの変換 `transform` を、`points` の `count` 個の点へその場で当てる。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの、kome の失敗なら `End`
/// - 後: 行列か並びが NULL か数が 0 以下なら InvalidParameter、恒等の行列なら点に触れずに Ok、他は点を初めから順に変えて Ok。触れられない点で access violation (その前の点は変わっている) @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va, i32), fn(&Matrix, Point) -> Point) -> Result<Reply, End>)]
fn move_points(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (handle, points, count): (u32, Va, i32), transform: fn(&Matrix, Point) -> Point) -> Result<Reply, End> {
    let matrix = match held_object::<Matrix>(ctx, api, handle)? {
        Ok(matrix) => matrix,
        Err(status) => return Ok(status.reply()),
    };
    if points.get() == 0 || count <= 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    if matrix.is_identity() {
        return Ok(Status::Ok.reply());
    }
    let moved = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut at = points;
        for _ in 0..count {
            let down = at.wrapping_add(4);
            let point = Point { x: Real::from_bits(memory.read_u32(at)?), y: Real::from_bits(memory.read_u32(down)?) };
            let Point { x, y } = transform(&matrix, point);
            memory.write_u32(at, x.bits())?;
            memory.write_u32(down, y.bits())?;
            at = at.wrapping_add(8);
        }
        Ok(())
    })?;
    Ok(Reply::after(ctx.or_raise(moved), Status::Ok.reply()))
}

/// INT の点の並びの変換 `transform` を、`points` の `count` 個の点へ当てる。GDI+ は全ての点を REAL の写しに読んでから変換し、丸めて書き戻す。
///
/// # 契約
/// - 拒む: [`held_object`] と [`objects::read_points`] の拒むもの、kome の失敗なら `End`
/// - 後: 読めない点があれば access violation で何も書かない。行列が NULL か数が 0 なら InvalidParameter、他は変換した点を [`Real::to_int`] で丸めて書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va, usize), fn(&Matrix, Point) -> Point) -> Result<Reply, End>)]
fn move_whole_points(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (handle, points, count): (u32, Va, usize), transform: fn(&Matrix, Point) -> Point) -> Result<Reply, End> {
    let copy = match objects::read_points(ctx, api, (points, count), whole)? {
        Ok(copy) => copy,
        Err(reply) => return Ok(reply),
    };
    let matrix = match held_object::<Matrix>(ctx, api, handle)? {
        Ok(matrix) => matrix,
        Err(status) => return Ok(status.reply()),
    };
    if count == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut at = points;
        for point in &copy {
            let Point { x, y } = transform(&matrix, *point);
            memory.write_u32(at, x.to_int())?;
            memory.write_u32(at.wrapping_add(4), y.to_int())?;
            at = at.wrapping_add(8);
        }
        Ok(())
    })?;
    Ok(Reply::after(ctx.or_raise(written), Status::Ok.reply()))
}

