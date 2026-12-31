//! シェルのウィンドウとポインターの機器を尋ねる関数 (user32 の `GetShellWindow`・`GetPointerDevices`・`GetPointerInfo`)。
//!
//! Windows 実機 (guest/shellwin.golden) で測った:
//! - GetShellWindow は他のプロセスのクラス `Progman`、題 `Program Manager` の見えるウィンドウを返し、最後のエラーは変えない。
//! - sake の機器にポインター (タッチとペン) は無いので、答えは機器の無い Windows と同じ。GetPointerDevices の入れ物が NULL なら
//!   数に 0 を書いて TRUE、入れ物があれば数を変えずに FALSE と 15299、数の番地が NULL なら ERROR_INVALID_PARAMETER。
//! - GetPointerInfo はどの番号でも何も書かずに FALSE と ERROR_INVALID_PARAMETER。

#[cfg(test)]
mod tests;

use sake_winapi::args::Index;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::window::SHELL;

/// 入れ物を渡した GetPointerDevices の、機器が無いときの最後のエラー。
const NO_POINTER_DEVICES: WinError = WinError::code::<15299>();

/// `GetShellWindow`。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: シェルのウィンドウ。最後のエラーは変えない @test(the_shell_window_is_fixed) @test(sake::guests shellwin::the_default_host_matches_windows)
pub const fn get_shell_window((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(SHELL))
}

/// `GetPointerDevices(数の番地, 入れ物)`。
///
/// # Errors
///
/// 数を書けない番地。
///
/// # 契約
/// - 後: このモジュールの頭の規則 @test(pointer_devices_are_none) @test(sake::guests shellwin::the_default_host_matches_windows)
pub fn get_pointer_devices(mut guest: Guest<'_>, (count, devices): (Va, Ptr)) -> Result<Answer, Halt> {
    if count.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    if devices != Ptr::new(0) {
        return Ok(Answer::fail(NO_POINTER_DEVICES, FALSE));
    }
    refuse_fault(guest.write(count, &0u32.to_le_bytes()), User32Case::PointerCountUnwritable)?;
    Ok(Answer::new(TRUE))
}

/// `GetPointerInfo(番号, POINTER_INFO)`。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 何も書かずに FALSE と ERROR_INVALID_PARAMETER @test(pointer_devices_are_none) @test(sake::guests shellwin::the_default_host_matches_windows)
pub const fn get_pointer_info((): (), (_, _): (Index, Ptr)) -> Result<Answer, Halt> {
    Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE))
}
