//! 生の入力: 登録 (RegisterRawInputDevices) と、登録したプロセスへ届く WM_INPUT の中身 (RAWINPUT)。
//!
//! Windows 実機 (808、guest/rawmsg.golden) で測った規則:
//! - 登録したプロセスのウィンドウが前面なら、機器の出来事ごとに WM_INPUT が、同じ出来事の普通のメッセージの前に入る。受け手は登録の
//!   ウィンドウ、NULL ならフォーカスのウィンドウ。カーソルがウィンドウの外でも届く。旗 RIDEV_NOLEGACY なら普通のメッセージは入らない。
//! - メッセージの位置は動く前のカーソル。続く動きの WM_MOUSEMOVE は一つに重なるが、WM_INPUT は重ならない。
//! - SetCursorPos と、KEYEVENTF_UNICODE の文字は WM_INPUT にならない。SendInput の入力の機器のハンドルは 0。

use sake_user32_core::rawwords::serial_handle;
pub use sake_user32_core::rawreg::{PAGE_GENERIC, Registrations, USAGE_KEYBOARD, USAGE_MOUSE};
pub use sake_user32_core::rawdata::{Origin, Raw, button_flags, wheel_flags};

use super::queue_input;
use sake::end::End;

use sake::win::api::unsupported;
use crate::input::cases::InputCase;
use crate::{Hwnd, User};
use sake::win::{Env, state};

/// WM_INPUT。
pub use sake_user32_core::wm::WM_INPUT;

/// 入力の通し番号 `serial` の生の入力のハンドル (WM_INPUT の lParam)。
///
/// # 契約
/// - 後: 0 でなく、2^31 個の続く番号の中で違うハンドル @kani(raw_handles)
pub(super) const fn handle(serial: u64) -> u32 {
    serial_handle(serial)
}

/// 使い道 `usage` の機器の出来事 `raw` を、登録したプロセスへ WM_INPUT で積む。普通のメッセージも作るかを答える。
///
/// # 契約
/// - 拒む: [`Registrations::route`] の拒むもの、前面のプロセスにフォーカスのウィンドウの無い NULL の受け手、列へ積む途中の失敗
/// - 後: 前面のウィンドウのプロセスが登録していれば、受け手 (NULL ならフォーカスのウィンドウ) の列に WM_INPUT がある (受け手がもう無ければ積まない)。登録が RIDEV_NOLEGACY なら偽、他は真 @test(sake::guests rawmsg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, &mut Env, u16, Raw) -> Result<bool, End>)]
pub(super) fn sent(user: &mut User, env: &mut Env<'_>, usage: u16, raw: Raw) -> Result<bool, End> {
    const API: &str = "WM_INPUT";
    let front = user.desktop.activation.foreground().and_then(|hwnd| user.window(hwnd.0)).map(|window| window.thread);
    let front = front.and_then(|thread| env.kernel.process_of(thread).ok().map(|process| (thread, process)));
    let mut found = None;
    for (process, registrations) in &user.raw_inputs {
        let active = front.filter(|(_, owner)| owner == process);
        if let Some(route) = registrations.route(usage, active.is_some()).map_err(|case| unsupported(API, case))? {
            found = active.map(|(thread, _)| (thread, route));
        }
    }
    let Some((thread, route)) = found else { return Ok(true) };
    let target = if route.target == 0 {
        let queue = user.queues.get(&thread).ok_or(state("前面のスレッドの列が無い"))?;
        queue.focus.hwnd().ok_or(unsupported(API, InputCase::RawWithoutFocus))?
    } else {
        Hwnd(route.target)
    };
    if user.window(target.0).is_some() {
        queue_input(user, env, target, (WM_INPUT, 0, 0), super::Kind::Raw(raw), raw.origin().extra())?;
    }
    Ok(route.legacy)
}


#[cfg(kani)]
mod proofs;
