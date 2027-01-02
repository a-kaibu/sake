//! 道へ線とベジエを足し、図形を区切る。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::path::Path;
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, DataLength, GpPath};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::State;
use crate::objects::{answer, held_mut};

/// 道 `path` を `change` で変える。
pub(super) fn edit(state: State<'_>, path: GpPath, change: impl FnOnce(&mut Path) -> Status) -> Result<Answer, Halt> {
    match held_mut(state.paths, path.0)? {
        Ok(path) => Ok(answer(change(path))),
        Err(status) => Ok(answer(status)),
    }
}

/// 道へ足すゲストの点の数。道が NULL か数が 0 なら InvalidParameter、数が負なら OutOfMemory。
pub(super) fn counted(path: GpPath, count: DataLength) -> Result<usize, Status> {
    let count = usize::try_from(count.0.cast_signed()).map_err(|_| Status::OutOfMemory)?;
    if path.0 == 0 || count == 0 {
        return Err(Status::InvalidParameter);
    }
    Ok(count)
}

/// ゲストの点の並びを足す。数が負のときは、道が NULL でなければ `negative` を答える (REAL の版と整数の版で違う)。
fn listed(mut state: State<'_>, path: GpPath, (at, count): (Va, DataLength), negative: Status, real: impl Fn(u32) -> Real, add: fn(&mut Path, &[Point]) -> Status) -> Result<Answer, Halt> {
    let count = match counted(path, count) {
        Ok(count) => count,
        Err(Status::OutOfMemory) => return Ok(answer(negative)),
        Err(status) => return Ok(answer(status)),
    };
    let points = state.points((at, count), real)?;
    edit(state, path, |found| add(found, &points))
}

/// `GdipStartPathFigure(道)`。
///
/// # 契約
/// - 後: [`Path::start_figure`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn start_path_figure(state: State<'_>, (path,): (GpPath,)) -> Result<Answer, Halt> {
    edit(state, path, |path| {
        path.start_figure();
        Status::Ok
    })
}

/// `GdipClosePathFigure(道)`。
///
/// # 契約
/// - 後: [`Path::close_figure`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn close_path_figure(state: State<'_>, (path,): (GpPath,)) -> Result<Answer, Halt> {
    edit(state, path, |path| {
        path.close_figure();
        Status::Ok
    })
}

/// `GdipClosePathFigures(道)`。
///
/// # 契約
/// - 後: [`Path::close_figures`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn close_path_figures(state: State<'_>, (path,): (GpPath,)) -> Result<Answer, Halt> {
    edit(state, path, |path| {
        path.close_figures();
        Status::Ok
    })
}

/// `GdipAddPathLine(道, x, y, x, y)`。
///
/// # 契約
/// - 後: 二点の [`Path::add_lines`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn add_path_line(state: State<'_>, (path, x1, y1, x2, y2): (GpPath, Real, Real, Real, Real)) -> Result<Answer, Halt> {
    edit(state, path, |path| path.add_lines(&[Point { x: x1, y: y1 }, Point { x: x2, y: y2 }]))
}

/// `GdipAddPathLineI`。[`add_path_line`] の整数の版。
///
/// # 契約
/// - 後: 整数の二点の [`Path::add_lines`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn add_path_line_i(state: State<'_>, (path, x1, y1, x2, y2): (GpPath, Coord, Coord, Coord, Coord)) -> Result<Answer, Halt> {
    let [x1, y1, x2, y2] = [x1.0, y1.0, x2.0, y2.0].map(|value| state.arithmetic.whole(value));
    add_path_line(state, (path, x1, y1, x2, y2))
}

/// `GdipAddPathBezier(道, 始点, 制御点, 制御点, 終点)`。
///
/// # 契約
/// - 後: 四点の [`Path::add_beziers`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn add_path_bezier(state: State<'_>, (path, x1, y1, x2, y2, x3, y3, x4, y4): (GpPath, Real, Real, Real, Real, Real, Real, Real, Real)) -> Result<Answer, Halt> {
    edit(state, path, |path| path.add_beziers(&[[x1, y1], [x2, y2], [x3, y3], [x4, y4]].map(|[x, y]| Point { x, y })))
}

/// `GdipAddPathBezierI`。[`add_path_bezier`] の整数の版。
///
/// # 契約
/// - 後: 整数の四点の [`Path::add_beziers`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn add_path_bezier_i(state: State<'_>, (path, x1, y1, x2, y2, x3, y3, x4, y4): (GpPath, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Answer, Halt> {
    let [x1, y1, x2, y2, x3, y3, x4, y4] = [x1.0, y1.0, x2.0, y2.0, x3.0, y3.0, x4.0, y4.0].map(|value| state.arithmetic.whole(value));
    add_path_bezier(state, (path, x1, y1, x2, y2, x3, y3, x4, y4))
}

/// `GdipAddPathLine2(道, 点, 数)`。
///
/// # 契約
/// - 後: 道が NULL か数が 0 以下なら InvalidParameter、他は [`Path::add_lines`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn add_path_line2(state: State<'_>, (path, at, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    listed(state, path, (at, count), Status::InvalidParameter, Real::from_bits, Path::add_lines)
}

/// `GdipAddPathLine2I`。[`add_path_line2`] の整数の版。
///
/// # 契約
/// - 後: 数が負なら OutOfMemory、他は整数の点の [`add_path_line2`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn add_path_line2_i(state: State<'_>, (path, at, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    listed(state, path, (at, count), Status::OutOfMemory, |value| arithmetic.whole(value.cast_signed()), Path::add_lines)
}

/// `GdipAddPathBeziers(道, 点, 数)`。
///
/// # 契約
/// - 後: 道が NULL か数が 0 以下なら InvalidParameter、他は [`Path::add_beziers`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn add_path_beziers(state: State<'_>, (path, at, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    listed(state, path, (at, count), Status::InvalidParameter, Real::from_bits, Path::add_beziers)
}

/// `GdipAddPathBeziersI`。[`add_path_beziers`] の整数の版。
///
/// # 契約
/// - 後: 数が負なら OutOfMemory、他は整数の点の [`add_path_beziers`] @test(sake::guests gdippthb::the_default_host_matches_windows)
pub fn add_path_beziers_i(state: State<'_>, (path, at, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    listed(state, path, (at, count), Status::OutOfMemory, |value| arithmetic.whole(value.cast_signed()), Path::add_beziers)
}
