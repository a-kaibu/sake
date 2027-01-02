//! dwmapi の、枠を広げる・ぼかす指定と、合成を扱う残りの関数 (CI の Windows 実機 guest/dwmget.golden)。

use sake_winapi::args::{EnumNumber, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::portable::{PtrDiff, SizeT};
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::FALSE;

use super::{DwmapiCase, E_INVALIDARG, Framed, S_OK, Target, once, refused, target};
use crate::gesture::near;

const fn invalid_window() -> Answer {
    Answer::fail(WinError::INVALID_WINDOW_HANDLE, E_INVALIDARG)
}

/// `DwmExtendFrameIntoClientArea(ウィンドウ, 余白)`。広げた枠は画面の合成だけに現れる。
///
/// # 契約
/// - 拒む: 読めない余白 (Windows はアクセス違反)
/// - 後: 子とデスクトップは E_INVALIDARG、無いハンドルは E_INVALIDARG と ERROR_INVALID_WINDOW_HANDLE、最上位は S_OK @test(only_top_windows_take_frame_settings)
///
/// # Errors
/// 上の拒むもの。
pub fn extend_frame(mut view: Framed<'_>, (hwnd, margins): (Hwnd, Va)) -> Result<Answer, Halt> {
    let _: [u8; 16] = refuse_fault(view.guest.read(margins), DwmapiCase::UnreadableValue)?;
    Ok(match target(view.windows, hwnd) {
        Target::TopLevel => once(&mut view.composition.extended, S_OK),
        Target::Child | Target::Desktop => Answer::new(E_INVALIDARG),
        Target::Missing => invalid_window(),
    })
}

/// `DwmEnableBlurBehindWindow(ウィンドウ, 指定)`。ぼかしは画面の合成だけに現れる。
///
/// # 契約
/// - 拒む: 読めない指定、デスクトップ
/// - 後: 無いハンドルは ERROR_INVALID_WINDOW_HANDLE、子と NULL の指定と、旗が 1 から 7 の外は E_INVALIDARG、他は S_OK @test(only_top_windows_take_frame_settings)
///
/// # Errors
/// 上の拒むもの。
pub fn enable_blur(mut view: Framed<'_>, (hwnd, blur): (Hwnd, Ptr)) -> Result<Answer, Halt> {
    match target(view.windows, hwnd) {
        Target::Missing => return Ok(invalid_window()),
        Target::Child => return Ok(Answer::new(E_INVALIDARG)),
        Target::Desktop => return Err(refused(DwmapiCase::UnmeasuredAttribute)),
        Target::TopLevel => {}
    }
    if blur == Ptr::new(0) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let flags = u32::from_le_bytes(refuse_fault(view.guest.read(near(blur)?), DwmapiCase::UnreadableValue)?);
    Ok(Answer::new(if (1..=7).contains(&flags) { S_OK } else { E_INVALIDARG }))
}

/// `DwmDefWindowProc(ウィンドウ, メッセージ, wParam, lParam, 結果)`。
///
/// # 契約
/// - 拒む: 0x400 以上のメッセージ
/// - 後: 扱わずに FALSE。結果の受け取り先には書かない @test(the_default_procedure_handles_nothing)
///
/// # Errors
/// 上の拒むもの。
pub fn def_window_proc(_view: Framed<'_>, (_, message, _, _, _): (Hwnd, EnumNumber, SizeT, PtrDiff, Ptr)) -> Result<Answer, Halt> {
    if message.0 >= 0x400 {
        return Err(refused(DwmapiCase::UnmeasuredMessage));
    }
    Ok(Answer::new(FALSE))
}

/// `DwmEnableComposition(する)`。合成は止められず、どの値も S_OK。
///
/// # 契約
/// - 後: S_OK @test(composition_is_always_on)
///
/// # Errors
/// 無い。
pub const fn enable_composition(_view: Framed<'_>, (_,): (Number,)) -> Result<Answer, Halt> {
    Ok(Answer::new(S_OK))
}

/// `DwmFlush()`。合成の待ちは無い。
///
/// # 契約
/// - 後: S_OK @test(composition_is_always_on)
///
/// # Errors
/// 無い。
pub const fn flush(_view: Framed<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(S_OK))
}

/// `DwmInvalidateIconicBitmaps(ウィンドウ)`。タスクバーの絵は無い。
///
/// # 契約
/// - 拒む: NULL とデスクトップ
/// - 後: ゲストのウィンドウは S_OK、無いハンドルは E_INVALIDARG と ERROR_INVALID_WINDOW_HANDLE @test(only_top_windows_take_frame_settings)
///
/// # Errors
/// 上の拒むもの。
pub fn invalidate_iconic(view: Framed<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    match target(view.windows, hwnd) {
        Target::TopLevel | Target::Child => Ok(Answer::new(S_OK)),
        Target::Missing if hwnd.0 != 0 => Ok(invalid_window()),
        Target::Missing | Target::Desktop => Err(refused(DwmapiCase::UnmeasuredAttribute)),
    }
}
