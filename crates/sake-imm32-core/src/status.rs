//! 入力文脈の状態 (imm32 の `ImmGetOpenStatus`・`ImmSetOpenStatus`・`ImmGetConversionStatus`・`ImmSetConversionStatus`)、
//! 変換中の文字のフォント (`ImmSetCompositionFontA`) と、既定の IME のウィンドウ (`ImmGetDefaultIMEWnd`)。
//!
//! 全て Windows 実機 (guest/imewnd.golden・imewnd.ja-golden・imestatus.ja-golden) で測った:
//! - 初めは閉じていて、文の方式は 8 (IME_SMODE_PHRASEPREDICT)、変換の方式は 1 (IME_CMODE_NATIVE)、日本語版 Windows では 0x19
//!   (IME_CMODE_NATIVE・IME_CMODE_FULLSHAPE・IME_CMODE_ROMAN)。
//! - 開け閉めの値は渡したまま覚え、1 から 2 も変化になる。
//! - NULL でない入力文脈なら、読むのも書くのも最後のエラーは 0 になり、書くのは同じ値でも TRUE。
//! - NULL の入力文脈は、書けば FALSE と ERROR_INVALID_HANDLE、読めば 0 で最後のエラーを変えない。
//! - 値が変わり、その入力文脈の付いたウィンドウにフォーカスがあれば、そのウィンドウへ WM_IME_NOTIFY (IMN_SETOPENSTATUS か、変わった方の
//!   IMN_SETCONVERSIONMODE・IMN_SETSENTENCEMODE をこの順) を送る。
//!   変換中の文字のフォントは、同じ値でも IMN_SETCOMPOSITIONFONT を送る。
//! - ImmGetDefaultIMEWnd は、NULL とこのスレッドのウィンドウなら、ウィンドウのあるスレッドに一つの既定の IME のウィンドウ。ウィンドウの無い
//!   スレッドの NULL は NULL。どれも最後のエラーを変えない。無いウィンドウは NULL と ERROR_INVALID_WINDOW_HANDLE。

pub mod notify;
#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{Himc, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::Imm32Case;
use crate::window::Imm;

/// 入力文脈の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Status {
    /// IME を開いているか (ImmSetOpenStatus の値のまま。0 なら閉じている)。
    pub open: u32,
    /// 変換の方式 (IME_CMODE_* の組)。
    pub conversion: u32,
    /// 文の方式 (IME_SMODE_* の組)。
    pub sentence: u32,
}

impl Status {
    /// 作ったばかりの入力文脈の状態。
    const fn initial(page: CodePage) -> Status {
        match page {
            CodePage::Western => Status { open: 0, conversion: 0x01, sentence: 8 },
            CodePage::Japanese => Status { open: 0, conversion: 0x19, sentence: 8 },
        }
    }
}

/// 呼んだスレッドの入力文脈 `context` の状態。NULL は `None`。まだ書いていなければ [`Status::initial`]。
fn held(state: &Imm<'_>, context: Himc) -> Result<Option<Status>, Halt> {
    if context.0 == 0 {
        return Ok(None);
    }
    if state.contexts.existing(state.thread) != Some(context.0) {
        return Err(Halt::Refused(Imm32Case::UnknownContext.into()));
    }
    Ok(Some(state.contexts.statuses.get(&context.0).copied().absent(Absent::Unset, Status::initial(state.page))))
}

/// `ImmGetOpenStatus(入力文脈)`。開け閉めの値と最後のエラー 0。NULL は FALSE で最後のエラーを変えない。
///
/// # Errors
///
/// 既定の他の入力文脈。
///
/// # 契約
/// - 後: @test(sake::guests imewnd::the_default_host_matches_windows) @test(sake::guests japan::imestatus::the_japanese_host_matches_windows)
pub fn imm_get_open_status(state: Imm<'_>, (context,): (Himc,)) -> Result<Answer, Halt> {
    Ok(match held(&state, context)? {
        Some(now) => Answer::fail(WinError::SUCCESS, now.open),
        None => Answer::new(FALSE),
    })
}

/// `ImmGetConversionStatus(入力文脈, 変換の方式の番地, 文の方式の番地)`。二つの方式を書いて TRUE と最後のエラー 0。NULL の入力文脈は
/// 何も書かずに FALSE で、最後のエラーを変えない。
///
/// # Errors
///
/// 既定の他の入力文脈、どちらかの番地が NULL、書けない番地。
///
/// # 契約
/// - 後: @test(sake::guests imewnd::the_default_host_matches_windows)
pub fn imm_get_conversion_status(mut state: Imm<'_>, (context, conversion, sentence): (Himc, Va, Va)) -> Result<Answer, Halt> {
    let Some(now) = held(&state, context)? else { return Ok(Answer::new(FALSE)) };
    if conversion.get() == 0 || sentence.get() == 0 {
        return Err(Halt::Refused(Imm32Case::NullStatusOut.into()));
    }
    state.guest.write(conversion, &now.conversion.to_le_bytes())?;
    state.guest.write(sentence, &now.sentence.to_le_bytes())?;
    Ok(Answer::fail(WinError::SUCCESS, TRUE))
}

/// `ImmGetDefaultIMEWnd(ウィンドウ)`。NULL と自分のウィンドウは、このスレッドの既定の IME のウィンドウ (ウィンドウの無いスレッドは 0)。
/// 無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE。
///
/// # Errors
///
/// 他のスレッドのウィンドウ、表に無くても本当のウィンドウである番号、ハンドルが尽きた。
///
/// # 契約
/// - 後: @test(sake::guests imewnd::the_default_host_matches_windows)
pub fn imm_get_default_ime_wnd(state: Imm<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if hwnd.0 != 0 {
        match state.desk.thread_of(hwnd) {
            Some(owner) if owner == state.thread => {}
            Some(_) => return Err(Halt::Refused(Imm32Case::OtherThreadsWindow.into())),
            None => {
                let error = state.desk.stray(hwnd).map_err(|case| Halt::Refused(case.into()))?;
                return Ok(Answer::fail(error, 0));
            }
        }
    }
    let window = state.desk.default_window(state.thread).map_err(Halt::Exhausted)?;
    Ok(Answer::new(window.map(|window| window.0).absent(Absent::Unset, 0)))
}
