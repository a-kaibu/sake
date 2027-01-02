//! キーの出来事と、ホストのウィンドウのフォーカスと復元。

use super::inject::queue_input;
use super::{INPUT, OTHER_APP_THREAD, deliver};
use sake_user32_core::input::modifying;
use sake_num::{Absent, OrAbsent};
use sake_user32_core::keys::{self, Press};
use crate::cases::User32Case;
use sake_user32_core::input::{Kind, WM_KEYDOWN, WM_KEYUP};
use super::steps::{Raise, activation_steps, deactivation_steps};
use sake_user32_core::hotkey::{Chord, release_lparam};
use sake_user32_core::keys::{VK_MENU, VK_F10};
use crate::{Message, TickCount};
use sake::end::End;
use sake::host::{Scan, Vk};
use sake::win::api::unsupported;
use sake::win::{Env, state};
use crate::User;
use sake_user32_core::wm::{WM_SYSKEYDOWN, WM_SYSKEYUP};


/// キーの出来事一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct KeyEvent {
    /// 仮想キー。
    pub(super) vk: Vk,
    /// 走査コード。
    pub(super) scan: Scan,
    /// 押したか。
    pub(super) down: bool,
    /// VK_PACKET の文字。
    pub(super) packet: Option<u16>,
    /// 普通のメッセージを積むか (生の入力の登録が断らなければ真)。
    pub(super) legacy: bool}

/// 非同期のキーの状態を変え、`legacy` でこのアプリが前面ならフォーカスのウィンドウへ WM_KEYDOWN・WM_KEYUP を積む。
#[flux_rs::spec(fn(&mut User, &mut Env, KeyEvent, u32) -> Result<(), End>)]
pub(super) fn key(user: &mut User, env: &mut Env<'_>, KeyEvent { vk, scan, down, packet, legacy }: KeyEvent, extra: u32) -> Result<(), End> {
    let (generic, side) = keys::sides(vk, scan);
    let was_down = user.desktop.keys.down(side.absent(Absent::Omitted, generic));
    user.desktop.keys.press_async(generic, side, down);
    // ホットキーの押下はウィンドウへ送らない。離しは送るが、前は押していた印を付けない。
    let vk = u32::from(generic.0);
    if down && crate::hotkey::pressed(user, env, Chord { modifiers: modifying(&user.desktop.keys).flags(), vk }, was_down)? {
        return Ok(());
    }
    let swallowed = !down && user.desktop.hot_keys.release(vk);
    // Alt だけを押して離すキー (他の修飾キーが無い) は WM_SYSKEYDOWN・WM_SYSKEYUP で届ける。他のキーとの組と F10 は測っていない。
    let held = modifying(&user.desktop.keys);
    let lone_alt = generic == VK_MENU && !held.shift && !held.control && !held.win;
    if !lone_alt && (held.alt || generic == VK_F10 || generic == VK_MENU) && !user.grabbed(true) {
        return Err(unsupported(INPUT, User32Case::AltOrF10Key));
    }
    if lone_alt && down {
        user.desktop.alt_tap = None;
    }
    if !legacy {
        return Ok(());
    }
    let Some((_, focus)) = user.keyboard()? else { return Ok(()) };
    let message = match (lone_alt, down) {
        (false, true) => WM_KEYDOWN,
        (false, false) => WM_KEYUP,
        (true, true) => WM_SYSKEYDOWN,
        (true, false) => WM_SYSKEYUP};
    let lparam = release_lparam(keys::key_lparam(scan, Press { alt: lone_alt && down, was_down: was_down && down, down }), swallowed);
    queue_input(user, env, focus, (message, u32::from(generic.0), lparam), Kind::Key { side, down, packet }, extra)
}

/// 利用者が最小化したウィンドウを戻す (Windows のタスクバーのボタン): そのウィンドウへ WM_SYSCOMMAND の SC_RESTORE を投函する。
/// 最小化したウィンドウが無ければ何もしない。
pub(super) fn host_restore(user: &mut User, env: &mut Env<'_>) -> Result<(), End> {
    let Some(hwnd) = user.iconics.first_minimized() else { return Ok(()) };
    let thread = user.window(hwnd.0).ok_or(state("最小化したウィンドウが無い"))?.thread;
    let time = TickCount::at(env.kernel.now());
    let pt = user.desktop.cursor;
    crate::msg::post(user, env, thread, Message { hwnd: hwnd.0, message: crate::syscommand::WM_SYSCOMMAND, wparam: u64::from(crate::syscommand::SC_RESTORE), lparam: 0, time, pt })
}

/// ホストのウィンドウのフォーカスが変わった: 他のアプリへ移る・戻る。
pub(super) fn host_focus(user: &mut User, env: &mut Env<'_>, focused: bool) -> Result<(), End> {
    if user.desktop.activation.focused() == focused {
        return Ok(());
    }
    if user.desktop.activation.coming().is_some() {
        return Err(unsupported(INPUT, User32Case::ForegroundComing));
    }
    user.desktop.activation.set_focused(focused);
    if focused {
        let Some(hwnd) = user.desktop.last_active.take().filter(|hwnd| user.window(hwnd.0).is_some_and(crate::Window::visible)) else {
            return Ok(());
        };
        user.activate(hwnd, false);
        let steps = activation_steps(user, hwnd, OTHER_APP_THREAD, Raise::Moved)?;
        deliver(user, env, hwnd, steps)
    } else {
        let Some(hwnd) = user.desktop.activation.active() else { return Ok(()) };
        user.desktop.activation.deactivate();
        user.desktop.last_active = Some(hwnd);
        deliver(user, env, hwnd, deactivation_steps(hwnd, OTHER_APP_THREAD))
    }
}
