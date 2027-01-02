//! タッチの入力を受けるウィンドウ (user32 の RegisterTouchWindow・UnregisterTouchWindow・IsTouchWindow)。
//!
//! Windows 実機 (808、guest/rawinput.golden の touch.*) で測った: 旗はウィンドウに残り、登録し直すと置き換わる。登録していない
//! ウィンドウの IsTouchWindow は FALSE で旗に触れず、UnregisterTouchWindow は TRUE。知らない旗は ERROR_INVALID_FLAGS、無い
//! ウィンドウは ERROR_INVALID_WINDOW_HANDLE。成功は最後のエラーを変えない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_save::Save;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::gesture::Rotation;
use crate::inputcase::InputCase;
use crate::stray::{Strays, missing};
use crate::windows::Windows;

/// 触れる装置への指定を覚える状態。
#[derive(Clone, Debug, Default, Save)]
pub struct Digitizer {
    /// 電源の設定の知らせの登録。
    pub power: crate::power::Registrations,
    /// ウィンドウごとの登録の旗 (RegisterTouchWindow)。
    pub touches: BTreeMap<Hwnd, u32>,
    /// 画面の回転の好み。
    pub rotation: Rotation,
}

/// 掌を待たずに知らせる (TWF_WANTPALM)。
const WANT_PALM: u32 = 2;
/// Windows が受ける旗の全て (TWF_FINETOUCH・TWF_WANTPALM)。
const KNOWN: u32 = 1 | WANT_PALM;

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// ウィンドウごとの登録の旗。
    pub touches: &'a mut BTreeMap<Hwnd, u32>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// RegisterTouchWindow の旗 `flags` を受けるか。
///
/// # 契約
/// - 拒む: TWF_FINETOUCH (Windows で測っていない)
/// - 後: 知らない旗は偽、0 と TWF_WANTPALM は真 @kani(touch_flags) @test(sake::guests rawinput::the_default_host_matches_windows)
const fn accepted(flags: u32) -> Result<bool, InputCase> {
    if flags & !KNOWN != 0 {
        Ok(false)
    } else if flags == 0 || flags == WANT_PALM {
        Ok(true)
    } else {
        Err(InputCase::FineTouch)
    }
}

/// `RegisterTouchWindow`。
///
/// # Errors
///
/// TWF_FINETOUCH と、表に無くても本当のウィンドウである番号。
///
/// # 契約
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、知らない旗は ERROR_INVALID_FLAGS で FALSE。他はウィンドウに旗を置いて TRUE @test(a_registration_replaces_the_flags) @test(sake::guests rawinput::the_default_host_matches_windows)
pub fn register_touch_window(view: View<'_>, (hwnd, flags): (Hwnd, Flags)) -> Result<Answer, Halt> {
    let fits = accepted(flags.0).map_err(|case| Halt::Refused(Case::from(case)))?;
    if !view.windows.contains_key(&hwnd) {
        return missing(&view.strays, hwnd, FALSE);
    }
    if !fits {
        return Ok(Answer::fail(WinError::INVALID_FLAGS, FALSE));
    }
    view.touches.insert(hwnd, flags.0);
    Ok(Answer::new(TRUE))
}

/// `UnregisterTouchWindow`。
///
/// # Errors
///
/// 無いウィンドウ。
///
/// # 契約
/// - 後: 登録を除いて (登録していなくても) TRUE @test(a_registration_replaces_the_flags) @test(sake::guests rawinput::the_default_host_matches_windows)
pub fn unregister_touch_window(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if !view.windows.contains_key(&hwnd) {
        return Err(Halt::Refused(Case::from(User32Case::MissingWindow)));
    }
    view.touches.remove(&hwnd);
    Ok(Answer::new(TRUE))
}

/// `IsTouchWindow`。
///
/// # Errors
///
/// 無いウィンドウと、書けない受け取り先。
///
/// # 契約
/// - 後: 登録があれば旗を書いて TRUE、無ければ受け取り先に触れずに FALSE @test(only_a_registered_window_is_told) @test(sake::guests rawinput::the_default_host_matches_windows)
pub fn is_touch_window(mut view: View<'_>, (hwnd, out): (Hwnd, Va)) -> Result<Answer, Halt> {
    if !view.windows.contains_key(&hwnd) {
        return Err(Halt::Refused(Case::from(User32Case::MissingWindow)));
    }
    let Some(flags) = view.touches.get(&hwnd).copied() else {
        return Ok(Answer::new(FALSE));
    };
    refuse_fault(view.guest.write(out, &flags.to_le_bytes()), InputCase::UnwritableTouchFlags)?;
    Ok(Answer::new(TRUE))
}
