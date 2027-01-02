//! 道に図形を足す関数。

use sake_gdiplus_rules::path::Path;
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, DataLength, Extent, GpPath};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::State;
use crate::objects::{answer, held_mut};

/// 道に、位置と大きさ `place` の図形を `add` で足す。
fn add_shape(state: State<'_>, path: GpPath, place: [Real; 4], add: impl FnOnce(&mut Path, [Real; 4]) -> Status) -> Result<Answer, Halt> {
    match held_mut(state.paths, path.0)? {
        Ok(path) => Ok(answer(add(path, place))),
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipAddPathEllipse(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 道が NULL なら InvalidParameter、他は楕円を足して Ok ([`Path::add_ellipse`]) @test(sake_gdiplus_core::path::calls::tests::a_shape_is_the_rules_shape)
pub fn add_path_ellipse(state: State<'_>, (path, x, y, width, height): (GpPath, Real, Real, Real, Real)) -> Result<Answer, Halt> {
    add_shape(state, path, [x, y, width, height], Path::add_ellipse)
}

/// `GdipAddPathEllipseI(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: [`add_path_ellipse`] と同じで、整数は最も近い REAL に直す @test(sake_gdiplus_core::path::calls::tests::a_shape_is_the_rules_shape)
pub fn add_path_ellipse_i(state: State<'_>, (path, x, y, width, height): (GpPath, Coord, Coord, Extent, Extent)) -> Result<Answer, Halt> {
    add_shape(state, path, [x.0, y.0, width.0, height.0].map(Real::from_int), Path::add_ellipse)
}

/// `GdipAddPathRectangle(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 道が NULL なら InvalidParameter、他は長方形を足して Ok ([`Path::add_rectangle`]) @test(sake_gdiplus_core::path::calls::tests::a_shape_is_the_rules_shape)
pub fn add_path_rectangle(state: State<'_>, (path, x, y, width, height): (GpPath, Real, Real, Real, Real)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    add_shape(state, path, [x, y, width, height], |path, place| path.add_rectangle(place, arithmetic))
}

/// `GdipAddPathRectangleI(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: [`add_path_rectangle`] と同じで、整数は最も近い REAL に直す @test(sake_gdiplus_core::path::calls::tests::a_shape_is_the_rules_shape)
pub fn add_path_rectangle_i(state: State<'_>, (path, x, y, width, height): (GpPath, Coord, Coord, Extent, Extent)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    let place = [x.0, y.0, width.0, height.0].map(|value| arithmetic.whole(value));
    add_shape(state, path, place, |path, place| path.add_rectangle(place, arithmetic))
}

/// `count` 個の長方形 (左、上、幅、高さ) を読んで、順に道に足す。
fn add_rectangles(mut state: State<'_>, (path, rects, count): (GpPath, Va, DataLength), real: impl Fn(u32) -> Real) -> Result<Answer, Halt> {
    let Some(count) = usize::try_from(count.0.cast_signed()).ok().filter(|count| *count > 0 && path.0 != 0 && rects.get() != 0) else { return Ok(answer(Status::InvalidParameter)) };
    let corners = state.points((rects, count.saturating_mul(2)), real)?;
    let arithmetic = state.arithmetic;
    match held_mut(state.paths, path.0)? {
        Ok(path) => {
            for &[at, size] in corners.as_chunks::<2>().0 {
                let status = path.add_rectangle([at.x, at.y, size.x, size.y], arithmetic);
                if status != Status::Ok {
                    return Ok(answer(status));
                }
            }
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipAddPathRectangles(道, REAL の長方形, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、点が多過ぎれば `ManyPoints`、読めなければ access violation で道は変わらない
/// - 後: 道か長方形が NULL か数が 1 より少なければ InvalidParameter、他は長方形を順に足して Ok ([`Path::add_rectangle`]) @test(sake::guests gdiprd::the_default_host_matches_windows)
pub fn add_path_rectangles(state: State<'_>, args: (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    add_rectangles(state, args, Real::from_bits)
}

/// `GdipAddPathRectanglesI(道, INT の長方形, 数)`。
///
/// # 契約
/// - 拒む: [`add_path_rectangles`] の拒むもの
/// - 後: 数が負なら他の引数によらず OutOfMemory。他は [`add_path_rectangles`] と同じで、整数は最も近い REAL に直す @test(sake::guests gdiprd::the_default_host_matches_windows)
pub fn add_path_rectangles_i(state: State<'_>, args: (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    if args.2.0.cast_signed() < 0 {
        return Ok(answer(Status::OutOfMemory));
    }
    let arithmetic = state.arithmetic;
    add_rectangles(state, args, |value| arithmetic.whole(value.cast_signed()))
}

/// 読んだ点の多角形を道に足す。
fn add_points(mut state: State<'_>, path: GpPath, points: (Va, usize), real: impl Fn(u32) -> Real) -> Result<Answer, Halt> {
    let points = state.points(points, real)?;
    match held_mut(state.paths, path.0)? {
        Ok(path) => Ok(answer(path.add_polygon(&points))),
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipAddPathPolygon(道, REAL の点, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、点が多過ぎれば `ManyPoints`、読めなければ access violation で道は変わらない
/// - 後: 道か点が NULL か三点より少なければ InvalidParameter、他は多角形を足して Ok ([`Path::add_polygon`]) @test(sake_gdiplus_core::path::calls::tests::a_polygon_is_the_rules_polygon)
pub fn add_path_polygon(state: State<'_>, (path, points, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    let Some(count) = usize::try_from(count.0.cast_signed()).ok().filter(|count| *count >= 3 && path.0 != 0 && points.get() != 0) else { return Ok(answer(Status::InvalidParameter)) };
    add_points(state, path, (points, count), Real::from_bits)
}

/// `GdipAddPathPolygonI(道, INT の点, 数)`。
///
/// # 契約
/// - 拒む: [`add_path_polygon`] の拒むもの
/// - 後: 数が負なら他の引数によらず OutOfMemory。点は NULL でも確かめずに全て読み、続けて、道が NULL か三点より少なければ InvalidParameter、他は最も近い REAL に直した多角形を足して Ok @test(sake_gdiplus_core::path::calls::tests::a_polygon_is_the_rules_polygon)
pub fn add_path_polygon_i(state: State<'_>, (path, points, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    let Ok(count) = usize::try_from(count.0.cast_signed()) else { return Ok(answer(Status::OutOfMemory)) };
    let arithmetic = state.arithmetic;
    add_points(state, path, (points, count), |value| arithmetic.whole(value.cast_signed()))
}
