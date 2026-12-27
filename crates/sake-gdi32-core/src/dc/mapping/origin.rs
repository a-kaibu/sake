//! 原点を置いて読む関数 (gdi32 の `SetViewportOrgEx` の類、guest/formstay.golden)。

use sake_geom::Point;
use sake_raster::gdi::map::{Mapping, Side};
use sake_winapi::args::{Coord, Hdc};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::super::calls::point_bytes;
use super::{Maps, NullDc, changed, told, told_pair};

/// 原点の置き方。
type Moving = fn(&mut Mapping, Side, Point<i32>) -> Point<i32>;

/// 原点を置くか動かし、前の原点を POINT に書いて TRUE。
fn move_origin(mut state: Maps<'_>, change: Moving, side: Side, (dc, x, y, old): (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(NullDc::Handle.answer(FALSE));
    }
    let before = changed(state.dcs, dc, |map| change(map, side, Point { x: x.0, y: y.0 }))?;
    told_pair(&mut state.guest, old, before)?;
    Ok(Answer::new(TRUE))
}

/// `SetViewportOrgEx`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn set_viewport_org_ex(state: Maps<'_>, args: (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    move_origin(state, Mapping::set_origin, Side::Viewport, args)
}

/// `SetWindowOrgEx`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn set_window_org_ex(state: Maps<'_>, args: (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    move_origin(state, Mapping::set_origin, Side::Window, args)
}

/// `OffsetViewportOrgEx`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn offset_viewport_org_ex(state: Maps<'_>, args: (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    move_origin(state, Mapping::offset_origin, Side::Viewport, args)
}

/// `OffsetWindowOrgEx`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn offset_window_org_ex(state: Maps<'_>, args: (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    move_origin(state, Mapping::offset_origin, Side::Window, args)
}

/// 原点を POINT に書いて TRUE。DC でないか NULL の POINT なら何も書かず FALSE (どれも最後のエラーは変えない。
/// guest/formstay.golden)。
fn get_origin(mut state: Maps<'_>, side: Side, (dc, point): (Hdc, Va)) -> Result<Answer, Halt> {
    let (Some(place), false) = (state.dcs.placement(dc), point.get() == 0) else { return Ok(Answer::new(FALSE)) };
    let origin = place.map().origin(side);
    told(&mut state.guest, point, &point_bytes(origin))?;
    Ok(Answer::new(TRUE))
}

/// `GetViewportOrgEx`
///
/// # Errors
///
/// 書けない出力先。
pub fn get_viewport_org_ex(state: Maps<'_>, args: (Hdc, Va)) -> Result<Answer, Halt> {
    get_origin(state, Side::Viewport, args)
}

/// `GetWindowOrgEx`
///
/// # Errors
///
/// 書けない出力先。
pub fn get_window_org_ex(state: Maps<'_>, args: (Hdc, Va)) -> Result<Answer, Halt> {
    get_origin(state, Side::Window, args)
}
