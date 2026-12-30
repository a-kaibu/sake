//! DC と標準のオブジェクトを問う関数: `GetStockObject`・`GetCurrentObject`・`GetDeviceGammaRamp`。
//!
//! Windows 実機 (guest/stock.golden・guest/gdi.golden・guest/palette.golden) で測った。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Hdc, Index, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::TRUE;

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::dibits::gamma_ramp;
use crate::state::DcState;

/// `GetCurrentObject` の種類の番号。
const OBJ_PEN: u32 = 1;
const OBJ_BRUSH: u32 = 2;
const OBJ_PAL: u32 = 5;
const OBJ_FONT: u32 = 6;
const OBJ_BITMAP: u32 = 7;
const OBJ_COLORSPACE: u32 = 14;

/// 処理の関数が借りる状態。
pub trait Table {
    /// DC の状態。DC でなければ `None`。
    fn state(&self, dc: Hgdi) -> Option<&DcState>;

    /// `DeleteDC` で消した DC か。
    fn dead(&self, dc: Hgdi) -> bool;

    /// 標準のオブジェクトの `index` 番のハンドル。
    fn stock(&self, index: u32) -> Option<Hgdi>;

    /// `GetStockObject` が NULL を返すと測った番号か。
    fn absent_stock(&self, index: u32) -> bool;
}

/// `GetStockObject`。NULL を返すと測った番号 (-1・9・0x7FFFFFFF) は 0。最後のエラーは変えない。
///
/// # Errors
///
/// 測っていない番号。
pub fn get_stock_object(table: &mut dyn Table, (index,): (Index,)) -> Result<Answer, Halt> {
    if table.absent_stock(index.0) {
        return Ok(Answer::new(0));
    }
    match table.stock(index.0) {
        Some(handle) => Ok(Answer::new(handle.0)),
        None => Err(Halt::Refused(Gdi32Case::UnmeasuredIndex.into())),
    }
}

/// `GetCurrentObject`。NULL の DC は `ERROR_INVALID_HANDLE` で 0、消した DC は 0。他は選んでいるオブジェクトのハンドル:
/// ペン 1、ブラシ 2、パレット 5 (メモリ DC は既定のパレットを返す)、フォント 6、ビットマップ 7 (メモリ DC は既定の
/// 1x1 もハンドルを返す)、色空間 14。領域 8 や他の種類は 0。最後のエラーは変えない。
///
/// # Errors
///
/// NULL でも DC でもないハンドルと、ビットマップの無い DC のビットマップ。
pub fn get_current_object(table: &mut dyn Table, (dc, kind): (Hdc, ValueType)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    let dc = Hgdi(dc.0);
    if table.dead(dc) {
        return Ok(Answer::new(0));
    }
    let Some(state) = table.state(dc) else { return Err(Halt::Refused(Gdi32Case::NotDc.into())) };
    let handle = match kind.0 {
        OBJ_PEN => state.pen.handle().0,
        OBJ_BRUSH => state.brush.0,
        OBJ_PAL => state.palette.0,
        OBJ_FONT => state.font.handle().0,
        OBJ_COLORSPACE => state.attributes.color_space().0,
        OBJ_BITMAP => match state.bitmap() {
            Some(bitmap) => bitmap.0,
            None => return Err(Halt::Refused(Gdi32Case::DcWithoutBitmap.into())),
        },
        _ => 0,
    };
    Ok(Answer::new(handle))
}

/// `GetDeviceGammaRamp` の引数のほかに借りるもの。
pub struct Ramp<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 表を書くゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `GetDeviceGammaRamp`: 赤・緑・青の各 256 段の恒等の表 (段 i は i * 257) を書き、最後のエラーを 0 にして TRUE。
///
/// # Errors
///
/// DC でないハンドルと、書けない出力先。
pub fn get_device_gamma_ramp(mut ramps: Ramp<'_>, (dc, ramp): (Hdc, Va)) -> Result<Answer, Halt> {
    if ramps.table.state(Hgdi(dc.0)).is_none() {
        return Err(Halt::Refused(Gdi32Case::NotDc.into()));
    }
    refuse_fault(ramps.guest.write(ramp, &gamma_ramp()), Gdi32Case::UnwritableOut)?;
    Ok(Answer::fail(WinError::SUCCESS, TRUE))
}
