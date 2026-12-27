//! `GdipDrawImage`・`GdipDrawImageI`・`GdipDrawImageRect`・`GdipDrawImageRectI`・`GdipDrawImageRectRect`・`GdipDrawImageRectRectI`・`GdipDrawImagePoints`・`GdipDrawImagePointsI`・
//! `GdipDrawImagePointsRect`・`GdipDrawImagePointsRectI`。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Coord, DataLength, EnumNumber, Extent, GpAttributes, GpGraphics, GpImage};
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::Point as Corner;
use sake_gdiplus_rules::paint::slant;
use sake_vector::real::Real;

use super::{Place, draw};
use crate::Gdiplus;
use crate::attributes::Attributes;
use crate::cases::GdiplusCase;
use crate::objects::{self, read_points, whole};
use crate::status::{Answer as _, Status};

/// 絵を描く関数。
pub static APIS: [Api; 10] = [
    api!(Gdiplus, "GdipDrawImage", draw_image),
    api!(Gdiplus, "GdipDrawImageI", draw_image_i),
    api!(Gdiplus, "GdipDrawImageRect", draw_image_rect),
    api!(Gdiplus, "GdipDrawImageRectI", draw_image_rect_i),
    api!(Gdiplus, "GdipDrawImageRectRect", draw_image_rect_rect),
    api!(Gdiplus, "GdipDrawImageRectRectI", draw_image_rect_rect_i),
    api!(Gdiplus, "GdipDrawImagePoints", draw_image_points),
    api!(Gdiplus, "GdipDrawImagePointsI", draw_image_points_i),
    api!(Gdiplus, "GdipDrawImagePointsRect", draw_image_points_rect),
    api!(Gdiplus, "GdipDrawImagePointsRectI", draw_image_points_rect_i),
];

/// 画素を単位にする長さの単位 (`UnitPixel`)。
const PIXEL_UNIT: u32 = 2;

/// `GdipDrawImage(描く先, 絵, x, y)`。
///
/// # 契約
/// - 後: [`draw`] の、絵の大きさのままの答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Real, Real)) -> Result<Reply, End>)]
fn draw_image(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y): (GpGraphics, GpImage, Real, Real)) -> Result<Reply, End> {
    draw(ctx, "GdipDrawImage", (graphics.0, image.0), Place { at: (x, y), size: None, part: None, adjust: None, slant: None })
}

/// `GdipDrawImageI(描く先, 絵, x, y)`。
///
/// # 契約
/// - 後: [`draw`] の、絵の大きさのままの答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Coord, Coord)) -> Result<Reply, End>)]
fn draw_image_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y): (GpGraphics, GpImage, Coord, Coord)) -> Result<Reply, End> {
    draw(ctx, "GdipDrawImageI", (graphics.0, image.0), Place { at: (Real::from_int(x.0), Real::from_int(y.0)), size: None, part: None, adjust: None, slant: None })
}

/// `GdipDrawImageRect(描く先, 絵, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 後: [`draw`] の答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Real, Real, Real, Real)) -> Result<Reply, End>)]
fn draw_image_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y, width, height): (GpGraphics, GpImage, Real, Real, Real, Real)) -> Result<Reply, End> {
    draw(ctx, "GdipDrawImageRect", (graphics.0, image.0), Place { at: (x, y), size: Some((width, height)), part: None, adjust: None, slant: None })
}

/// `GdipDrawImageRectI(描く先, 絵, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 後: [`draw`] の答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
fn draw_image_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y, width, height): (GpGraphics, GpImage, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    let size = (Real::from_int(width.0), Real::from_int(height.0));
    draw(ctx, "GdipDrawImageRectI", (graphics.0, image.0), Place { at: (Real::from_int(x.0), Real::from_int(y.0)), size: Some(size), part: None, adjust: None, slant: None })
}

/// 元の範囲を指定する呼び出しの、単位と属性と打ち切りの関数。
#[derive(Clone, Copy, Debug)]
struct Options {
    /// 元の範囲の長さの単位。
    unit: u32,
    /// `ImageAttributes`。
    attributes: u32,
    /// 描画の打ち切りを聞く関数。
    callback: Va,
}

/// 元の範囲を指定する呼び出し。単位が画素で、打ち切りの関数の無いものを描く。
///
/// # 契約
/// - 拒む: 画素でない単位なら `ImageUnit`、打ち切りの関数があれば `ImageCallback`、[`objects::held_object`] の拒むもの
/// - 後: [`draw`] の答え @test(sake::guests gdiprr::the_default_host_matches_windows) @test(sake::guests gdipia::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, u32), Place, Options) -> Result<Reply, End>)]
fn draw_part(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, ids: (u32, u32), place: Place, options: Options) -> Result<Reply, End> {
    if options.unit != PIXEL_UNIT {
        return Err(unsupported(api, GdiplusCase::ImageUnit));
    }
    if options.callback.get() != 0 {
        return Err(unsupported(api, GdiplusCase::ImageCallback));
    }
    let adjust = if options.attributes == 0 {
        None
    } else {
        match objects::held_object::<Attributes>(ctx, api, options.attributes)? {
            Ok(held) => held.for_bitmap(),
            Err(status) => return Ok(status.reply()),
        }
    };
    draw(ctx, api, ids, Place { adjust, ..place })
}

/// `GdipDrawImageRectRect(描く先, 絵, 描く先の x, y, 幅, 高さ, 元の x, y, 幅, 高さ, 単位, 属性, 打ち切りの関数, その引数)`。
///
/// # 契約
/// - 後: [`draw_part`] の答え @test(sake::guests gdiprr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Real, Real, Real, Real, Real, Real, Real, Real, EnumNumber, GpAttributes, Va, Va)) -> Result<Reply, End>)]
fn draw_image_rect_rect(
    ctx: &mut Ctx<'_, '_, Gdiplus>,
    (graphics, image, x, y, width, height, left, top, wide, tall, unit, attributes, callback, _): (GpGraphics, GpImage, Real, Real, Real, Real, Real, Real, Real, Real, EnumNumber, GpAttributes, Va, Va),
) -> Result<Reply, End> {
    let place = Place { at: (x, y), size: Some((width, height)), part: Some([left, top, wide, tall]), adjust: None, slant: None };
    draw_part(ctx, "GdipDrawImageRectRect", (graphics.0, image.0), place, Options { unit: unit.0, attributes: attributes.0, callback })
}

/// `GdipDrawImageRectRectI`。[`draw_image_rect_rect`] の整数の引数の版。
///
/// # 契約
/// - 後: [`draw_part`] の答え @test(sake::guests gdiprr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, EnumNumber, GpAttributes, Va, Va)) -> Result<Reply, End>)]
fn draw_image_rect_rect_i(
    ctx: &mut Ctx<'_, '_, Gdiplus>,
    (graphics, image, x, y, width, height, left, top, wide, tall, unit, attributes, callback, _): (GpGraphics, GpImage, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, EnumNumber, GpAttributes, Va, Va),
) -> Result<Reply, End> {
    let size = (Real::from_int(width.0), Real::from_int(height.0));
    let part = [left.0, top.0, wide.0, tall.0].map(Real::from_int);
    let place = Place { at: (Real::from_int(x.0), Real::from_int(y.0)), size: Some(size), part: Some(part), adjust: None, slant: None };
    draw_part(ctx, "GdipDrawImageRectRectI", (graphics.0, image.0), place, Options { unit: unit.0, attributes: attributes.0, callback })
}

/// 平行四辺形の描く先の呼び出し。点は左上と右上と左下の 3 つ。軸に沿う長方形は、始まりと大きさの指定と同じに描く。
///
/// # 契約
/// - 拒む: 点が 3 つでなければ `ImageShape`、[`read_points`] の拒むもの、[`draw_part`] の拒むもの
/// - 後: 点が NULL なら InvalidParameter、他は [`draw_part`] の答え @test(sake::guests gdipnp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, u32), PointList, Option<[Real; 4]>, Options) -> Result<Reply, End>)]
fn draw_points(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, ids: (u32, u32), PointList { at, count, real }: PointList, part: Option<[Real; 4]>, options: Options) -> Result<Reply, End> {
    if at.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    if count != 3 {
        return Err(unsupported(api, GdiplusCase::ImageShape));
    }
    let corners = match read_points(ctx, api, (at, 3), real)? {
        Ok(corners) => corners,
        Err(status) => return Ok(status),
    };
    let Ok([start, along, down]) = <[Corner; 3]>::try_from(corners) else { return Err(unsupported(api, GdiplusCase::ImageShape)) };
    let place = match slant::Corners::of([start, along, down]) {
        slant::Corners::Upright([x, y, width, height]) => Place { at: (x, y), size: Some((width, height)), part, adjust: None, slant: None },
        slant::Corners::Slant(slant) => Place { at: (Real::ZERO, Real::ZERO), size: None, part, adjust: None, slant: Some(slant) },
    };
    draw_part(ctx, api, ids, place, options)
}

/// ゲストの点の並び。
#[derive(Clone, Copy)]
struct PointList {
    /// 並びの番地。
    at: Va,
    /// 点の数。
    count: i32,
    /// 点の数の読み方。
    real: fn(u32) -> Real,
}

/// 元の範囲の指定の無い呼び出しの指定。
const WHOLE_IMAGE: Options = Options { unit: PIXEL_UNIT, attributes: 0, callback: Va::new(0) };

/// `GdipDrawImagePoints(描く先, 絵, 点, 数)`。
///
/// # 契約
/// - 後: [`draw_points`] の答え @test(sake::guests gdipnp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Va, DataLength)) -> Result<Reply, End>)]
fn draw_image_points(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, at, count): (GpGraphics, GpImage, Va, DataLength)) -> Result<Reply, End> {
    let corners = PointList { at, count: count.0.cast_signed(), real: Real::from_bits };
    draw_points(ctx, "GdipDrawImagePoints", (graphics.0, image.0), corners, None, WHOLE_IMAGE)
}

/// `GdipDrawImagePointsI`。[`draw_image_points`] の整数の点の版。
///
/// # 契約
/// - 後: [`draw_points`] の答え @test(sake::guests gdipnp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Va, DataLength)) -> Result<Reply, End>)]
fn draw_image_points_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, at, count): (GpGraphics, GpImage, Va, DataLength)) -> Result<Reply, End> {
    let corners = PointList { at, count: count.0.cast_signed(), real: whole };
    draw_points(ctx, "GdipDrawImagePointsI", (graphics.0, image.0), corners, None, WHOLE_IMAGE)
}

/// `GdipDrawImagePointsRect(描く先, 絵, 点, 数, 元の x, y, 幅, 高さ, 単位, 属性, 打ち切りの関数, その引数)`。
///
/// # 契約
/// - 後: [`draw_points`] の答え @test(sake::guests gdipnp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Va, DataLength, Real, Real, Real, Real, EnumNumber, GpAttributes, Va, Va)) -> Result<Reply, End>)]
fn draw_image_points_rect(
    ctx: &mut Ctx<'_, '_, Gdiplus>,
    (graphics, image, at, count, left, top, wide, tall, unit, attributes, callback, _): (GpGraphics, GpImage, Va, DataLength, Real, Real, Real, Real, EnumNumber, GpAttributes, Va, Va),
) -> Result<Reply, End> {
    let corners = PointList { at, count: count.0.cast_signed(), real: Real::from_bits };
    let options = Options { unit: unit.0, attributes: attributes.0, callback };
    draw_points(ctx, "GdipDrawImagePointsRect", (graphics.0, image.0), corners, Some([left, top, wide, tall]), options)
}

/// `GdipDrawImagePointsRectI`。[`draw_image_points_rect`] の整数の引数の版。
///
/// # 契約
/// - 後: [`draw_points`] の答え @test(sake::guests gdipnp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Va, DataLength, Coord, Coord, Extent, Extent, EnumNumber, GpAttributes, Va, Va)) -> Result<Reply, End>)]
fn draw_image_points_rect_i(
    ctx: &mut Ctx<'_, '_, Gdiplus>,
    (graphics, image, at, count, left, top, wide, tall, unit, attributes, callback, _): (GpGraphics, GpImage, Va, DataLength, Coord, Coord, Extent, Extent, EnumNumber, GpAttributes, Va, Va),
) -> Result<Reply, End> {
    let corners = PointList { at, count: count.0.cast_signed(), real: whole };
    let options = Options { unit: unit.0, attributes: attributes.0, callback };
    let part = [left.0, top.0, wide.0, tall.0].map(Real::from_int);
    draw_points(ctx, "GdipDrawImagePointsRectI", (graphics.0, image.0), corners, Some(part), options)
}
