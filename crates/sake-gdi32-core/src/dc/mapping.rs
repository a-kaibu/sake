//! 写像を置いて読む関数: マッピングモード・グラフィックスモード・伸幅 (gdi32 の `SetMapMode` の類、guest/gdixform.golden)。
//! 写像の計算は [`sake_raster::gdi::map`]、原点は [`origin`]、世界の変換と点の変換は [`transform`]。

pub mod origin;
#[cfg(test)]
mod tests;
pub mod transform;

use sake_geom::{Point, Size};
use sake_num::Ratio;
use sake_raster::gdi::map::{Graphics, Mapping, Mode, Scaled, Side};
use sake_winapi::args::{Coord, Factor, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::Dcs;
use super::calls::point_bytes;
use crate::cases::Gdi32Case;

/// GM_COMPATIBLE。
const GM_COMPATIBLE: u32 = 1;
/// GM_ADVANCED。
const GM_ADVANCED: u32 = 2;

/// 写像の関数の借りる状態。
pub struct Maps<'a> {
    /// DC の表。
    pub dcs: &'a mut dyn Dcs,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 画面の大きさ (MM_ISOTROPIC などの伸幅の元)。
    pub screen: Size<i32>,
    /// 呼んだプログラムの番地の幅 (LPtoDP の丸め)。
    pub width: Word,
}

/// NULL の DC を渡したときの最後のエラー (guest/gdixform.golden)。
#[derive(Clone, Copy)]
enum NullDc {
    /// ERROR_INVALID_PARAMETER (モードの切り替えと点の変換)。
    Parameter,
    /// ERROR_INVALID_HANDLE (伸幅・原点・世界の変換を置く API)。
    Handle,
    /// 変えない (値を読む API)。
    Kept,
}

impl NullDc {
    /// 失敗の値 `value` の答え。
    const fn answer(self, value: u32) -> Answer {
        match self {
            Self::Parameter => Answer::fail(WinError::INVALID_PARAMETER, value),
            Self::Handle => Answer::fail(WinError::INVALID_HANDLE, value),
            Self::Kept => Answer::new(value),
        }
    }
}

/// DC `dc` の写像を `change` で変えて、その値を返す。DC でないハンドルは扱わない。
fn changed<T>(dcs: &mut dyn Dcs, dc: Hdc, change: impl FnOnce(&mut Mapping) -> T) -> Result<T, Halt> {
    let mut change = Some(change);
    let mut answer = None;
    dcs.remap(dc, &mut |map| answer = change.take().map(|change| change(map)));
    answer.ok_or(Halt::Refused(Gdi32Case::NotDc.into()))
}

/// DC `dc` の写像。DC でないハンドルは扱わない。
fn map_of(dcs: &dyn Dcs, dc: Hdc) -> Result<Mapping, Halt> {
    dcs.placement(dc).map(|place| *place.map()).ok_or(Halt::Refused(Gdi32Case::NotDc.into()))
}

/// `at` に `bytes` を書く。書けない出力先は扱わない。
fn told(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    guest.write(at, bytes).or_fault()?.map_err(|_| Halt::Refused(Gdi32Case::UnwritablePoint.into()))
}

/// `at` が NULL でなければ POINT か SIZE を書く。
fn told_pair(guest: &mut Guest<'_>, at: Va, point: Point<i32>) -> Result<(), Halt> {
    if at.get() == 0 {
        return Ok(());
    }
    told(guest, at, &point_bytes(point))
}

/// SIZE の並び。
const fn size_point(size: Size<i32>) -> Point<i32> {
    Point { x: size.width, y: size.height }
}

/// `SetMapMode`: 前のモードを返す。範囲の外の番号は 0 (最後のエラーは変えない)。
///
/// # Errors
///
/// DC でも NULL でもないハンドル。
pub fn set_map_mode(state: Maps<'_>, (dc, mode): (Hdc, Number)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(NullDc::Parameter.answer(0));
    }
    let Some(mode) = Mode::new(mode.0) else {
        map_of(state.dcs, dc)?;
        return Ok(Answer::new(0));
    };
    let screen = state.screen;
    Ok(Answer::new(changed(state.dcs, dc, |map| map.set_mode(mode, screen).number())?))
}

/// `GetMapMode`
///
/// # Errors
///
/// DC でも NULL でもないハンドル。
pub fn get_map_mode(state: Maps<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(NullDc::Parameter.answer(0));
    }
    Ok(Answer::new(map_of(state.dcs, dc)?.mode().number()))
}

/// `SetGraphicsMode`: 前のモードを返す。範囲の外の番号は ERROR_INVALID_PARAMETER で 0。
///
/// # Errors
///
/// DC でも NULL でもないハンドル。
pub fn set_graphics_mode(state: Maps<'_>, (dc, mode): (Hdc, Number)) -> Result<Answer, Halt> {
    let graphics = match mode.0 {
        GM_COMPATIBLE => Graphics::Compatible,
        GM_ADVANCED => Graphics::Advanced,
        _ => return Ok(NullDc::Parameter.answer(0)),
    };
    if dc.0 == 0 {
        return Ok(NullDc::Parameter.answer(0));
    }
    let before = changed(state.dcs, dc, |map| map.set_graphics(graphics))?;
    Ok(Answer::new(graphics_number(before)))
}

/// グラフィックスモードの番号。
const fn graphics_number(graphics: Graphics) -> u32 {
    match graphics {
        Graphics::Compatible => GM_COMPATIBLE,
        Graphics::Advanced => GM_ADVANCED,
    }
}

/// `GetGraphicsMode`: NULL の DC は 0 で、最後のエラーは変えない (guest/gfxmode.golden)。
///
/// # Errors
///
/// DC でも NULL でもないハンドル。
pub fn get_graphics_mode(state: Maps<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(NullDc::Kept.answer(0));
    }
    Ok(Answer::new(graphics_number(map_of(state.dcs, dc)?.graphics())))
}

/// 伸幅を置き、前の伸幅を SIZE に書く。
fn set_extent(mut state: Maps<'_>, side: Side, (dc, x, y, old): (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(NullDc::Handle.answer(FALSE));
    }
    let (answer, before) = match changed(state.dcs, dc, |map| map.set_extent(side, Size { width: x.0, height: y.0 }))? {
        Ok(before) => (TRUE, before),
        Err(before) => (FALSE, before),
    };
    told_pair(&mut state.guest, old, size_point(before))?;
    Ok(Answer::new(answer))
}

/// `SetWindowExtEx`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn set_window_ext_ex(state: Maps<'_>, args: (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    set_extent(state, Side::Window, args)
}

/// `SetViewportExtEx`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn set_viewport_ext_ex(state: Maps<'_>, args: (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    set_extent(state, Side::Viewport, args)
}

/// 伸幅を SIZE に書いて TRUE。NULL の DC と NULL の SIZE は FALSE (最後のエラーは変えない)。
fn get_extent(mut state: Maps<'_>, side: Side, (dc, size): (Hdc, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(NullDc::Kept.answer(FALSE));
    }
    let extent = changed(state.dcs, dc, |map| map.extent(side))?;
    if size.get() == 0 {
        return Ok(Answer::new(FALSE));
    }
    told(&mut state.guest, size, &point_bytes(size_point(extent)))?;
    Ok(Answer::new(TRUE))
}

/// `GetWindowExtEx`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn get_window_ext_ex(state: Maps<'_>, args: (Hdc, Va)) -> Result<Answer, Halt> {
    get_extent(state, Side::Window, args)
}

/// `GetViewportExtEx`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn get_viewport_ext_ex(state: Maps<'_>, args: (Hdc, Va)) -> Result<Answer, Halt> {
    get_extent(state, Side::Viewport, args)
}

/// 伸幅を掛ける。失敗したビューポートは前の伸幅を書き、ウィンドウは何も書かない。
fn scale_extent(mut state: Maps<'_>, side: Side, dc: Hdc, by: Size<Ratio>, old: Va) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(NullDc::Handle.answer(FALSE));
    }
    let (scaled, unchanged) = changed(state.dcs, dc, |map| (map.scale_extent(side, by), map.extent(side)))?;
    match scaled {
        Scaled::Done(before) => {
            told_pair(&mut state.guest, old, size_point(before))?;
            Ok(Answer::new(TRUE))
        }
        Scaled::Refused => {
            if side == Side::Viewport {
                told_pair(&mut state.guest, old, size_point(unchanged))?;
            }
            Ok(Answer::new(FALSE))
        }
    }
}

/// `ScaleWindowExtEx`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn scale_window_ext_ex(state: Maps<'_>, (dc, x_num, x_den, y_num, y_den, old): (Hdc, Factor, Factor, Factor, Factor, Va)) -> Result<Answer, Halt> {
    let by = Size { width: Ratio { num: x_num.0, den: x_den.0 }, height: Ratio { num: y_num.0, den: y_den.0 } };
    scale_extent(state, Side::Window, dc, by, old)
}

/// `ScaleViewportExtEx`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn scale_viewport_ext_ex(state: Maps<'_>, (dc, x_num, x_den, y_num, y_den, old): (Hdc, Factor, Factor, Factor, Factor, Va)) -> Result<Answer, Halt> {
    let by = Size { width: Ratio { num: x_num.0, den: x_den.0 }, height: Ratio { num: y_num.0, den: y_den.0 } };
    scale_extent(state, Side::Viewport, dc, by, old)
}
