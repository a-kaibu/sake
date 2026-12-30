//! RegisterHotKey・UnregisterHotKey (Windows 実機 guest/smallwin.golden)。ホットキーは前面かどうかによらず届く。
//! WM_HOTKEY は登録したスレッドへ投函し、スレッドのホットキーは hwnd が NULL。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Chord, HotKeys, Taken, Unregistered, known_modifiers};
use crate::cases::User32Case;
use crate::windows::Windows;

sake_winapi::word_args! {
    u32, core::convert::identity;
    /// ホットキーの番号。
    HotKeyId,
    /// MOD_* の印の組。
    Modifiers,
    /// 仮想キーコード。
    VirtualKey,
}

sake_winapi::portable_low!(HotKeyId, Modifiers, VirtualKey);

/// ホットキーの送り先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Target {
    /// ウィンドウ (スレッドのホットキーは無し)。
    pub window: Option<Hwnd>,
    /// 登録したスレッド。
    pub thread: ThreadId,
}

/// ホットキーの登録の関数の状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 登録。
    pub hot_keys: &'a mut HotKeys<Target>,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 引数の `hwnd` の送り先。
///
/// # 契約
/// - 拒む: NULL でなく自分のスレッドのウィンドウでもなければ拒む
/// - 後: 呼んだスレッドと、NULL でなければそのウィンドウ @test(a_key_chord_is_held_once) @test(sake::guests smallwin::the_default_host_matches_windows)
fn target(view: &View<'_>, hwnd: Hwnd) -> Result<Target, Halt> {
    let thread = view.thread;
    if hwnd.0 == 0 {
        return Ok(Target { window: None, thread });
    }
    let window = view.windows.get(&hwnd).ok_or_else(|| refused(User32Case::MissingWindow))?;
    if window.thread != thread {
        return Err(refused(User32Case::OtherThreadsWindow));
    }
    Ok(Target { window: Some(hwnd), thread })
}

/// `RegisterHotKey`。
///
/// # Errors
///
/// [`target`] の拒む形と、知らない修飾の印。
///
/// # 契約
/// - 後: 登録して TRUE。同じキーの組の登録があれば ERROR_HOTKEY_ALREADY_REGISTERED で FALSE @test(a_key_chord_is_held_once) @test(sake::guests smallwin::the_default_host_matches_windows)
pub fn register_hot_key(view: View<'_>, (hwnd, id, modifiers, vk): (Hwnd, HotKeyId, Modifiers, VirtualKey)) -> Result<Answer, Halt> {
    let target = target(&view, hwnd)?;
    let modifiers = modifiers.0;
    if !known_modifiers(modifiers) {
        return Err(refused(User32Case::OtherHotKey));
    }
    Ok(match view.hot_keys.register(target, id.0, Chord { modifiers, vk: vk.0 }) {
        Ok(()) => Answer::new(TRUE),
        Err(Taken) => Answer::fail(WinError::HOTKEY_ALREADY_REGISTERED, FALSE),
    })
}

/// `UnregisterHotKey`。
///
/// # Errors
///
/// [`target`] の拒む形。
///
/// # 契約
/// - 後: その送り先と番号の登録を全て消して TRUE。無ければ ERROR_HOTKEY_NOT_REGISTERED で FALSE @test(a_key_chord_is_held_once) @test(sake::guests smallwin::the_default_host_matches_windows)
pub fn unregister_hot_key(view: View<'_>, (hwnd, id): (Hwnd, HotKeyId)) -> Result<Answer, Halt> {
    let target = target(&view, hwnd)?;
    Ok(match view.hot_keys.unregister(target, id.0) {
        Ok(()) => Answer::new(TRUE),
        Err(Unregistered) => Answer::fail(WinError::HOTKEY_NOT_REGISTERED, FALSE),
    })
}
