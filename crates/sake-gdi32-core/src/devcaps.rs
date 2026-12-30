//! `GetDeviceCaps` (guest/devcaps.golden・guest/dibcaps.golden)。値の表は実機の記録から持ち主の crate が作る。

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;

use sake_geom::Size;
use sake_num::{Absent, OrAbsent, Ratio, mul_div};
use sake_winapi::args::{Hdc, Index};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

/// 1 インチの長さ (0.1 mm の単位)。
const INCH_TENTHS: i32 = 254;
/// 画面の 1 インチの画素の数の 10 倍 (96 DPI)。
const DPI_TENTHS: i32 = 960;

/// 測った能力の表。
#[derive(Clone, Copy, Debug)]
pub struct Measured<'a> {
    /// 番号 0 から並べた値。
    pub values: &'a [i32],
    /// 測った最初の番号。
    pub first: i32,
    /// 測った最後の番号。
    pub last: i32,
    /// DC でないハンドルの最後のエラー。
    pub not_dc: WinError,
}

/// 処理の関数が借りる表。
pub trait Table {
    /// ハンドルのオブジェクトが DC か。オブジェクトが無ければ `None`。
    fn is_dc(&self, handle: Hgdi) -> Option<bool>;

    /// 測った能力。
    fn measured(&self) -> Measured<'_>;

    /// 画面の大きさ。
    fn screen(&self) -> Size<i32>;
}

/// 既定の画面で測った番号 `index` の値 `value` の、大きさ `screen` の画面での値。大きさの番号だけが画面で変わる: HORZRES・
/// DESKTOPHORZRES は幅、VERTRES・DESKTOPVERTRES は高さ、HORZSIZE・VERTSIZE は 96 DPI での長さ (mm、四捨五入)。
#[must_use]
fn caps_on(Size { width, height }: Size<i32>, index: i32, value: i32) -> i32 {
    match index {
        8 | 118 => width,
        10 | 117 => height,
        4 => mul_div(width, Ratio { num: INCH_TENTHS, den: DPI_TENTHS }),
        6 => mul_div(height, Ratio { num: INCH_TENTHS, den: DPI_TENTHS }),
        _ => value,
    }
}

/// 表 `values` の `index` 番を、大きさ `screen` の画面に合わせた値。表の外は 0。
#[must_use]
pub fn told(values: &[i32], screen: Size<i32>, index: i32) -> i32 {
    let value = usize::try_from(index).ok().and_then(|index| values.get(index)).copied().absent(Absent::NotFound, 0);
    caps_on(screen, index, value)
}

/// `GetDeviceCaps`: 画面・ウィンドウ・メモリ DC (選んだビットマップによらない) の測った能力。最後のエラーを変えない。
/// GDI のハンドルでも DC でもない値 (NULL を含む) は 0 と `ERROR_INVALID_HANDLE`。
///
/// # Errors
///
/// DC でない GDI のオブジェクト、測った範囲の外の番号。
pub fn get_device_caps(table: &mut dyn Table, (dc, index): (Hdc, Index)) -> Result<Answer, Halt> {
    let measured = table.measured();
    match table.is_dc(Hgdi(dc.0)) {
        Some(false) => return Err(Halt::Refused(Gdi32Case::NonDcGdiObject.into())),
        None => return Ok(Answer::fail(measured.not_dc, 0)),
        Some(true) => {}
    }
    let index = index.0.cast_signed();
    if index < measured.first || index > measured.last {
        return Err(Halt::Refused(Gdi32Case::IndexOutsideMeasured.into()));
    }
    Ok(Answer::new(told(measured.values, table.screen(), index).cast_unsigned()))
}
