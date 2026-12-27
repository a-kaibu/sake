//! パスに図形を足す関数。

use super::*;

/// `GdipAddPathEllipse(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は楕円を足して Ok ([`Path::add_ellipse`]) @test(sake::guests gdippath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Real, Real, Real, Real)) -> Result<Reply, End>)]
pub(super) fn add_path_ellipse(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, x, y, width, height): (GpPath, Real, Real, Real, Real)) -> Result<Reply, End> {
    add_shape(ctx, "GdipAddPathEllipse", path.0, [x, y, width, height], Path::add_ellipse)
}

/// `GdipAddPathEllipseI(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は整数を最も近い REAL に直した楕円を足して Ok ([`Path::add_ellipse`]) @test(sake::guests gdippath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
pub(super) fn add_path_ellipse_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, x, y, width, height): (GpPath, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    add_shape(ctx, "GdipAddPathEllipseI", path.0, [x.0, y.0, width.0, height.0].map(Real::from_int), Path::add_ellipse)
}

/// `GdipAddPathRectangle(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は長方形を足して Ok ([`Path::add_rectangle`]) @test(sake::guests gdippath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Real, Real, Real, Real)) -> Result<Reply, End>)]
pub(super) fn add_path_rectangle(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, x, y, width, height): (GpPath, Real, Real, Real, Real)) -> Result<Reply, End> {
    add_shape(ctx, "GdipAddPathRectangle", path.0, [x, y, width, height], Path::add_rectangle)
}

/// `GdipAddPathRectangleI(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は整数を最も近い REAL に直した長方形を足して Ok ([`Path::add_rectangle`]) @test(sake::guests gdippath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
pub(super) fn add_path_rectangle_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, x, y, width, height): (GpPath, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    add_shape(ctx, "GdipAddPathRectangleI", path.0, [x.0, y.0, width.0, height.0].map(Real::from_int), Path::add_rectangle)
}

/// `GdipAddPathPolygon(道, REAL の点, 数)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、点が多すぎれば `ManyPoints` の `End`
/// - 後: 道か点が NULL か三点より少なければ InvalidParameter、他は多角形を足して Ok ([`Path::add_polygon`])。読めない点があれば access violation で道は変わらない @test(sake::guests gdippath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn add_path_polygon(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, points, count): (GpPath, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GdipAddPathPolygon";
    let Some(count) = usize::try_from(count.0.cast_signed()).ok().filter(|count| *count >= 3 && path.0 != 0 && points.get() != 0) else { return Ok(Status::InvalidParameter.reply()) };
    match objects::read_points(ctx, API, (points, count), Real::from_bits)? {
        Ok(points) => match objects::held_mut::<Path>(ctx, API, path.0)? {
            Ok(path) => Ok(path.add_polygon(&points).reply()),
            Err(status) => Ok(status.reply()),
        },
        Err(reply) => Ok(reply),
    }
}

/// `GdipAddPathPolygonI(道, INT の点, 数)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、点が多すぎれば `ManyPoints` の `End`
/// - 後: 数が負なら他の引数によらず OutOfMemory。点は NULL でも確かめずに全て読み、読めない点があれば access violation。続けて、道が NULL か三点より少なければ InvalidParameter、他は最も近い REAL に直した多角形を足して Ok ([`Path::add_polygon`]) @test(sake::guests gdippath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn add_path_polygon_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, points, count): (GpPath, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GdipAddPathPolygonI";
    let Ok(count) = usize::try_from(count.0.cast_signed()) else { return Ok(Status::OutOfMemory.reply()) };
    match objects::read_points(ctx, API, (points, count), whole)? {
        Ok(points) => match objects::held_mut::<Path>(ctx, API, path.0)? {
            Ok(path) => Ok(path.add_polygon(&points).reply()),
            Err(status) => Ok(status.reply()),
        },
        Err(reply) => Ok(reply),
    }
}
