//! 状態を尋ねるか小さな指定をする関数の処理 (Windows 実機 guest/userask.golden)。

pub mod filter;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_winapi::args::{Handle, Hwnd, Number};
use sake_winapi::error::{WAIT_FAILED, WinError};
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

sake_core::cases! {
    /// 尋ねる関数の扱わない使い方。
    AskCase {
        OtherProcessHandle = "呼んだプロセスの他の IsImmersiveProcess",
        ImeStatusJapanese = "932 の設定の WINNLSGetEnableStatus (答えを測っていない)",
        IdleOfAnother = "呼んだプロセスでも NULL でもないハンドルの WaitForInputIdle (子のプロセスの入力待ちを測っていない)",
        UnwritableDeviceList = "GetRawInputDeviceList か GetRawInputBuffer の書けない数か入れ物 (Windows で測っていない)",
        FarPointer = "4 GiB より上の番地を読み書きする指定",
        ClientWindow = "MDI クライアントのある TranslateMDISysAccel",
        OtherThreadsWindow = "デスクトップか別のスレッドのウィンドウの ChangeWindowMessageFilterEx",
        FilterReset = "メッセージ 0 の MSGFLT_RESET",
        FilterHistory = "許したことも止めたこともないメッセージの止める指定と、止めた後で許す指定、プロセスの濾過に足したメッセージ",
    }
}

fn refused(case: AskCase) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 呼んだプロセスを表す擬似ハンドル (GetCurrentProcess)。
const CURRENT_PROCESS: u32 = u32::MAX;

/// ERROR_NOT_GUI_PROCESS。
const NOT_GUI_PROCESS: WinError = WinError::code::<1471>();

/// PT_MOUSE。
const MOUSE: u32 = 4;

/// MessageBeep。音の設定の無い Windows と同じで、鳴らさずに TRUE。最後のエラーは変えない。
///
/// # 契約
/// - 後: TRUE @test(sake::guests userask::the_default_host_matches_windows)
pub const fn message_beep((): (), (_kind,): (Number,)) -> Result<Answer, Halt> {
    Ok(Answer::new(TRUE))
}

/// NotifyWinEvent。SetWinEventHook の無い sake には知らせを受ける相手が無いので、何もせず戻る (戻り値の無い関数)。
///
/// # 契約
/// - 後: 最後のエラーを変えない @test(sake::guests appask::the_default_host_matches_windows)
pub const fn notify_win_event((): (), _: (Number, Hwnd, Number, Number)) -> Result<Answer, Halt> {
    Ok(Answer::new(0))
}

/// WaitForInputIdle。呼んだプロセス自身は、ウィンドウを作った後でも GUI のプロセスの扱いを受けない (guest/hookw.golden)。
///
/// # 契約
/// - 拒む: NULL でも呼んだプロセスの擬似ハンドルでもないハンドルは `Halt`
/// - 後: 擬似ハンドルは ERROR_NOT_GUI_PROCESS、NULL は ERROR_INVALID_HANDLE で WAIT_FAILED @test(idle_waits_answer_by_handle) @test(sake::guests hookw::the_default_host_matches_windows)
pub fn wait_for_input_idle((): (), (process, _timeout): (Handle, Number)) -> Result<Answer, Halt> {
    match process.0 {
        0 => Ok(Answer::fail(WinError::INVALID_HANDLE, WAIT_FAILED)),
        CURRENT_PROCESS => Ok(Answer::fail(NOT_GUI_PROCESS, WAIT_FAILED)),
        _ => Err(refused(AskCase::IdleOfAnother)),
    }
}

/// IsImmersiveProcess。
///
/// # 契約
/// - 拒む: NULL でも呼んだプロセスの擬似ハンドルでもないハンドルは `Halt`
/// - 後: NULL は ERROR_INVALID_PARAMETER で FALSE、擬似ハンドルは FALSE @test(immersive_process_answers_by_handle)
pub fn is_immersive_process((): (), (process,): (Handle,)) -> Result<Answer, Halt> {
    match process.0 {
        0 => Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
        CURRENT_PROCESS => Ok(Answer::new(FALSE)),
        _ => Err(refused(AskCase::OtherProcessHandle)),
    }
}

/// TranslateMDISysAccel。
///
/// # 契約
/// - 拒む: MDI クライアントのある呼び出しは `Halt`
/// - 後: NULL の MDI クライアントは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(mdi_accel_needs_a_client) @test(sake::guests userask::the_default_host_matches_windows)
pub fn translate_mdi_sys_accel((): (), (client, _message): (Hwnd, Ptr)) -> Result<Answer, Halt> {
    if client.0 != 0 {
        return Err(refused(AskCase::ClientWindow));
    }
    Ok(Answer::fail(WinError::INVALID_WINDOW_HANDLE, FALSE))
}

/// IsMouseInPointerEnabled。EnableMouseInPointer を呼んでいないプロセスは FALSE。
///
/// # 契約
/// - 後: FALSE @test(sake::guests userask::the_default_host_matches_windows)
pub const fn is_mouse_in_pointer_enabled((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(FALSE))
}

/// GetPointerType。ポインターの番号はマウスの 1 だけ。
///
/// # 契約
/// - 拒む: 書き込めない番地は `Halt`
/// - 後: 番号 1 と NULL でない番地は PT_MOUSE を書いて TRUE、他は ERROR_INVALID_PARAMETER で FALSE (何も書かない) @test(pointer_type_answers_only_the_mouse) @test(sake::guests userask::the_default_host_matches_windows)
pub fn get_pointer_type(mut guest: Guest<'_>, (id, kind): (Number, Va)) -> Result<Answer, Halt> {
    if id.0 != 1 || kind.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    guest.write(kind, &MOUSE.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}
