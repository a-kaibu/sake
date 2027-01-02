//! 入力: 画面とカーソル、非同期のキーの状態、活性のウィンドウと Z 順、入力の機器の出来事を
//! メッセージにする規則。
//!
//! 出来事 ([`InputEvent`]) はホストからも SendInput からも同じ [`inject`] を通る。キーは活性の
//! ウィンドウのスレッドのフォーカスへ、マウスはカーソルの下のウィンドウへ、ホイールはフォーカスへ
//! 届く (カーソルの下が他のアプリなら、そのアプリへ届くのでこのプロセスには来ない)。入力の
//! メッセージはスレッドの入力の列に積み、列の最後が同じウィンドウの WM_MOUSEMOVE なら置き換え、
//! 同じキーを押したままの WM_KEYDOWN なら繰り返しの数に足す (Windows 実機)。

pub mod activation;
pub(crate) mod api;
pub(crate) mod posting;
mod apply;
pub(crate) mod front;
pub(crate) mod quiet;
pub(crate) mod cases;
pub(crate) mod keyboard;
mod maximize;
pub(crate) mod focus;
mod desktop;
mod grab;
mod host;
mod inject;
mod messages;
pub(crate) mod late;
/// カーソルの位置と囲い。
pub(crate) mod cursor;
#[cfg(kani)]
mod proofs;
pub mod feeds;
pub mod pointer;
pub mod scans;
pub(crate) mod send;
pub(crate) mod buttons;
pub(crate) mod capture;
pub mod raw;
pub(crate) mod foreground;
pub(crate) mod show;
mod steps;
mod target;
pub mod track;
mod under;
pub use self::late::place;
pub use self::desktop::Desktop;
use self::desktop::on_screen;
pub(crate) use self::inject::{Motion, inject, mouse_move, move_sent};
use self::inject::queue_input;
pub(crate) use self::inject::{inject_event, ring};

use sake_user32_core::mapping::point_word;
use kome::ThreadId;

pub(crate) use self::target::mouse_target;
pub use self::apply::apply;
pub use sake_user32_core::input::{Click, Kind, Queued, WM_KEYDOWN, WM_KEYUP, WM_MOUSEMOVE};
pub use self::steps::{Raise, activation_steps, deactivation_steps};
pub(crate) use self::steps::{handed_over, size_and_move};
pub(super) use self::steps::{Focused, Place, activated_steps};
pub(crate) use self::front::topmost_shown;
pub(crate) use self::quiet::taken;
use sake_user32_core::keys::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use super::seq::Step;
use super::{Hwnd, Point};
use sake::end::End;
use sake::win::{Env, state};
use super::User;

/// WM_ACTIVATEAPP に渡す、他のアプリのスレッドの番号。このプロセスのどのスレッドの番号とも
/// 重ならない (スレッドの番号は 0x1004 から 4 ずつ)。
pub const OTHER_APP_THREAD: u32 = 0x0FFC;

pub use sake_user32_core::wm::{WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL, WM_ACTIVATE};
/// WM_ACTIVATE の wParam の WA_INACTIVE (活性でなくなる)。
pub const WA_INACTIVE: u32 = 0;
pub use sake_user32_core::wm::{WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGING, WM_WINDOWPOSCHANGED};
/// Z 順だけを変える SWP の組 (SWP_NOSIZE・SWP_NOMOVE)。
pub const SWP_ZORDER: u32 = 0x0003;
/// Z 順だけを変えた後の WM_WINDOWPOSCHANGED の組 (Windows 実機)。
pub const SWP_ZORDER_CHANGED: u32 = 0x0000_1803;

/// WS_EX_NOPARENTNOTIFY。
pub(super) const WS_EX_NOPARENTNOTIFY: u32 = 0x0000_0004;
/// 入力の名前 (扱わない使い方の報告に使う)。
const INPUT: &str = "入力";

/// クライアントの座標の lParam。
fn client_lparam(user: &User, hwnd: Hwnd, pt: Point) -> Result<u32, End> {
    let client = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?.client();
    Ok(point_lparam(client.to_client(pt)))
}

/// スレッド `thread` のウィンドウがマウスを捕まえていれば、まだ取り出していないボタンの入力をそこへ向ける ([`super::Queue::aim_buttons`])。
///
/// # 契約
/// - 拒む: 待ち行列が無ければ内部の不変条件の違反
/// - 後: 捕まえたウィンドウがそのスレッドのものなら、列のボタンの入力の宛先がそのウィンドウ。他は何もしない @test(sake::guests dlgspy::the_default_host_matches_windows)
pub(super) fn aim_buttons(user: &mut User, thread: ThreadId) -> Result<(), End> {
    let Some(capture) = user.desktop.capture else { return Ok(()) };
    let Some(client) = user.window(capture.0).filter(|window| window.thread == thread).map(super::Window::client) else { return Ok(()) };
    super::msg::queue(user, thread)?.aim_buttons(capture, client);
    Ok(())
}

/// 点の lParam (下位 16 ビットが横、上位が縦)。
///
/// # 契約
/// - 後: 下位 16 ビットが横、上位 16 ビットが縦の lParam (各々の下位 16 ビット) @test(the_input_scenario_matches_windows)
#[must_use]
pub const fn point_lparam(pt: Point) -> u32 {
    point_word(pt)
}

/// `hwnd` のスレッドへ、取り出すときに処理する段を積む。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反。kome の失敗なら `End`
/// - 後: 送り先のスレッドの、取り出すときに処理する段の列の終わりへ足し、そのスレッドを起こす @test(the_gui_scenario_matches_windows)
/// - 失敗: 変えうる env, user — 待ち行列を作るか段を積んだ後で起こす途中で止まる @test(the_gui_scenario_matches_windows)
/// - 順序: 段を積んでからスレッドを起こす @test(the_gui_scenario_matches_windows)
pub fn deliver(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd, steps: Vec<Step>) -> Result<(), End> {
    let thread = user.window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?.thread;
    super::msg::ensure_queue(user, env, thread)?;
    let queue = super::msg::queue(user, thread)?;
    queue.receive(steps);
    let wake = queue.wake;
    super::msg::signal_from(env, thread, wake)
}
