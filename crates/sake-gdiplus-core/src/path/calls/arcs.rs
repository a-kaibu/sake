//! `GdipAddPathArc`・`GdipAddPathPie` と整数の版。

use sake_gdiplus_rules::path::arc::Arc;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, Extent, GpPath};
use sake_winapi::step::{Answer, Halt};

use super::State;
use super::building::edit;

/// `GdipAddPathArc(道, x, y, 幅, 高さ, 始めの角, 回る角)`。
///
/// # 契約
/// - 後: [`add_arc`](sake_gdiplus_rules::path::Path::add_arc) @test(sake::guests gdiparc::the_default_host_matches_windows)
pub fn add_path_arc(state: State<'_>, (path, x, y, width, height, start, sweep): (GpPath, Real, Real, Real, Real, Real, Real)) -> Result<Answer, Halt> {
    edit(state, path, |path| path.add_arc(&Arc { rect: [x, y, width, height], start, sweep }))
}

/// `GdipAddPathArcI`。[`add_path_arc`] の、長方形が整数の版。
///
/// # 契約
/// - 後: 整数の長方形の [`add_path_arc`] @test(sake::guests gdiparc::the_default_host_matches_windows)
pub fn add_path_arc_i(state: State<'_>, (path, x, y, width, height, start, sweep): (GpPath, Coord, Coord, Extent, Extent, Real, Real)) -> Result<Answer, Halt> {
    let [x, y, width, height] = [x.0, y.0, width.0, height.0].map(Real::from_int);
    add_path_arc(state, (path, x, y, width, height, start, sweep))
}

/// `GdipAddPathPie(道, x, y, 幅, 高さ, 始めの角, 回る角)`。
///
/// # 契約
/// - 後: [`add_pie`](sake_gdiplus_rules::path::Path::add_pie) @test(sake::guests gdiparc::the_default_host_matches_windows)
pub fn add_path_pie(state: State<'_>, (path, x, y, width, height, start, sweep): (GpPath, Real, Real, Real, Real, Real, Real)) -> Result<Answer, Halt> {
    edit(state, path, |path| path.add_pie(&Arc { rect: [x, y, width, height], start, sweep }))
}

/// `GdipAddPathPieI`。[`add_path_pie`] の、長方形が整数の版。
///
/// # 契約
/// - 後: 整数の長方形の [`add_path_pie`] @test(sake::guests gdiparc::the_default_host_matches_windows)
pub fn add_path_pie_i(state: State<'_>, (path, x, y, width, height, start, sweep): (GpPath, Coord, Coord, Extent, Extent, Real, Real)) -> Result<Answer, Halt> {
    let [x, y, width, height] = [x.0, y.0, width.0, height.0].map(Real::from_int);
    add_path_pie(state, (path, x, y, width, height, start, sweep))
}
