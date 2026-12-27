//! ワールド変換の関数。

use crate::status::Answer;
use crate::Gdiplus;
use crate::objects;
use crate::status::Status;
use sake::end::End;
use sake::win::Reply;
use sake::win::args::EnumNumber;
use sake::win::args::GpGraphics;
use sake::win::args::GpMatrix;
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::matrix::Order;
use sake_vector::real::Real;
use super::Graphics;
use super::adjust;

/// ワールド変換を `change` の行列にする。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、`change` が `None` でも InvalidParameter で変えない。他は Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
fn turn<F: FnOnce(&Matrix) -> Option<Matrix>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, graphics: u32, change: F) -> Result<Reply, End> {
    adjust(ctx, api, graphics, |held| {
        held.world = change(&held.world).ok_or(Status::InvalidParameter)?;
        Ok(())
    })
}

/// 逆にできる行列だけを通す。
fn regular(matrix: Matrix) -> Option<Matrix> {
    matrix.inverted().map(|_| matrix)
}

/// `GdipGetWorldTransform(描く先, 行列)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`objects::held_mut`] の拒むもの
/// - 後: どちらかが NULL なら InvalidParameter、他は行列をワールド変換にして Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpMatrix)) -> Result<Reply, End>)]
pub(super) fn get_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, matrix): (GpGraphics, GpMatrix)) -> Result<Reply, End> {
    const API: &str = "GdipGetWorldTransform";
    let world = match objects::held_object::<Graphics>(ctx, API, graphics.0)? {
        Ok(held) => held.world,
        Err(status) => return Ok(status.reply()),
    };
    match objects::held_mut::<Matrix>(ctx, API, matrix.0)? {
        Ok(matrix) => {
            *matrix = world;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipSetWorldTransform(描く先, 行列)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`turn`] の拒むもの
/// - 後: どちらかが NULL か、行列が逆にできなければ InvalidParameter で変えない。他は行列にして Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpMatrix)) -> Result<Reply, End>)]
pub(super) fn set_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, matrix): (GpGraphics, GpMatrix)) -> Result<Reply, End> {
    const API: &str = "GdipSetWorldTransform";
    match objects::held_object::<Matrix>(ctx, API, matrix.0)? {
        Ok(matrix) => turn(ctx, API, graphics.0, |_| regular(matrix)),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipMultiplyWorldTransform(描く先, 行列, 順)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`turn`] の拒むもの
/// - 後: 描く先が NULL か順が 0 でも 1 でもないか、積が逆にできなければ InvalidParameter で変えない。行列が NULL なら何もせず Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpMatrix, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn multiply_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, matrix, order): (GpGraphics, GpMatrix, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipMultiplyWorldTransform";
    if matrix.0 == 0 {
        return adjust(ctx, API, graphics.0, |_| Ok(()));
    }
    match objects::held_object::<Matrix>(ctx, API, matrix.0)? {
        Ok(by) => turn(ctx, API, graphics.0, |world| Order::of(order.0).and_then(|order| regular(world.multiplied(&by, order)))),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipResetWorldTransform(描く先)`。
///
/// # 契約
/// - 拒む: [`turn`] の拒むもの
/// - 後: 恒等にして Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics,)) -> Result<Reply, End>)]
pub(super) fn reset_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics,): (GpGraphics,)) -> Result<Reply, End> {
    turn(ctx, "GdipResetWorldTransform", graphics.0, |_| Some(Matrix::IDENTITY))
}

/// `GdipRotateWorldTransform(描く先, 度, 順)`。
///
/// # 契約
/// - 拒む: [`turn`] の拒むもの
/// - 後: 順が 0 でも 1 でもなければ InvalidParameter、他は回して Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn rotate_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, degrees, order): (GpGraphics, Real, EnumNumber)) -> Result<Reply, End> {
    turn(ctx, "GdipRotateWorldTransform", graphics.0, |world| Order::of(order.0).map(|order| world.rotated(degrees, order)))
}

/// `GdipScaleWorldTransform(描く先, x の倍率, y の倍率, 順)`。
///
/// # 契約
/// - 拒む: [`turn`] の拒むもの
/// - 後: 順が 0 でも 1 でもないか、結果が逆にできなければ InvalidParameter で変えない。他は拡大して Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Real, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn scale_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, x, y, order): (GpGraphics, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn(ctx, "GdipScaleWorldTransform", graphics.0, |world| Order::of(order.0).and_then(|order| regular(world.scaled(x, y, order))))
}

/// `GdipTranslateWorldTransform(描く先, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn`] の拒むもの
/// - 後: 順が 0 でも 1 でもなければ InvalidParameter、他は移して Ok。移動の量は確かめない @test(sake::guests gdipworld::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Real, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn translate_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, x, y, order): (GpGraphics, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn(ctx, "GdipTranslateWorldTransform", graphics.0, |world| Order::of(order.0).map(|order| world.translated(x, y, order)))
}
