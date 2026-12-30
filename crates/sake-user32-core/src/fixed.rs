//! 状態を持たないか、機械で決まった値を返す関数。
//!
//! user32 の `GetDesktopWindow`・`DisableProcessWindowsGhosting`・`GetDoubleClickTime`・`GetCaretBlinkTime`・`SwapMouseButton`・
//! `GetDpiForSystem`。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_winapi::args::Bool32;
use sake_winapi::step::{Answer, Halt};

use crate::cases::User32Case;
use crate::dpi::metrics::SCREEN_DPI;
use crate::window::DESKTOP;

/// 二度押しの時間 (GetDoubleClickTime の既定、ミリ秒)。
pub const DOUBLE_CLICK_TIME: u32 = 500;
/// GetCaretBlinkTime の既定の点滅の間隔 (ミリ秒)。
pub const BLINK_MILLIS: u32 = 530;

/// `GetDesktopWindow`。全てのプロセスで同じハンドル (guest/desktopwin.golden)。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: デスクトップのハンドル。最後のエラーは変えない @test(the_fixed_answers) @test(sake::guests desktopwin::the_default_host_matches_windows)
pub const fn get_desktop_window((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(DESKTOP))
}

/// `DisableProcessWindowsGhosting`。sake は幽霊の窓を作らないので、止める働きは何も変えない (guest/noghost.golden)。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 最後のエラーを変えない (二度目も) @test(the_fixed_answers) @test(sake::guests noghost::the_default_host_matches_windows)
pub const fn disable_ghosting((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(0))
}

/// `GetDoubleClickTime`。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 取り出しが二度押しを決める時間と同じ 500 ミリ秒。最後のエラーは変えない @test(the_fixed_answers) @test(sake::guests msgstate::the_default_host_matches_windows)
pub const fn get_double_click_time((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(DOUBLE_CLICK_TIME))
}

/// `GetCaretBlinkTime`。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 530 ミリ秒 (変える関数は無い)。最後のエラーは変えない @test(the_fixed_answers) @test(sake::guests msgstate::the_default_host_matches_windows)
pub const fn get_caret_blink_time((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(BLINK_MILLIS))
}

/// `GetDpiForSystem`。CI の Windows の画面は倍率 100% なので、どの実行ファイルにも 96 (guest/dpisys.golden)。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 96。最後のエラーは変えない @test(the_fixed_answers) @test(sake::guests dpisys::the_default_host_matches_windows)
pub const fn get_dpi_for_system((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(SCREEN_DPI))
}

/// SwapMouseButton の引数 `swap` の答え (前に入れ替えていたか)。
///
/// # 契約
/// - 拒む: FALSE でなければ (左右を入れ替える。測っていない) `None`
/// - 後: FALSE なら前の状態の 0 (入れ替えていない) @kani(user_swap_mouse_button)
#[must_use]
pub const fn swapped_before(swap: u32) -> Option<u32> {
    if swap == 0 { Some(0) } else { None }
}

/// `SwapMouseButton`。
///
/// # Errors
///
/// FALSE でない引数は、左右を入れ替えた状態を測っていないので扱わない。
///
/// # 契約
/// - 後: 前に入れ替えていたか (0)。最後のエラーは変えない @test(only_the_unswapped_form_is_answered) @test(sake::guests swapbutton::the_default_host_matches_windows)
pub fn swap_mouse_button((): (), (swap,): (Bool32,)) -> Result<Answer, Halt> {
    swapped_before(swap.0).map(Answer::new).ok_or(Halt::Refused(Case::from(User32Case::SwapButtons)))
}
