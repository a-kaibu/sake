//! ウィンドウのメニューを替える関数: SetMenu・DrawMenuBar (NScripter はメニューつきで作ったウィンドウの WM_CREATE で
//! 項目の印を変えた後に SetMenu(ウィンドウ, 同じメニュー) を呼ぶ)。
//!
//! Windows 実機 (guest/setmenu.golden・setmenuerr.golden、隠れた NScripter の様式のウィンドウ) で測った規則:
//! - どちらも枠を変える SetWindowPos (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED) と同じに、
//!   WM_WINDOWPOSCHANGING (位置と大きさは 0)、WM_NCCALCSIZE (wParam 1、今のウィンドウの長方形)、WM_WINDOWPOSCHANGED
//!   (今の位置と大きさ、旗に SWP_NOREDRAW を足し、クライアントが変わらなければ SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE も
//!   足す。変われば既定の処理が WM_MOVE と WM_SIZE を送る) を送り、メニューがあれば最後に WM_UAHINITMENU を送る。
//!   メニューつきのウィンドウの WM_NCCALCSIZE の既定の処理は WM_UAHINITMENU を送り、まだ計っていないメニューなら
//!   項目ごとの WM_UAHMEASUREMENUITEM も送る ([`super::menu::calc_size`])。
//! - SetMenu はメニューを替えて TRUE。外したメニューは壊さない。メニューでないハンドルは何も送らずに FALSE と
//!   ERROR_INVALID_MENU_HANDLE。プロセスで最初の SetMenu と、計っていない最上段の項目のあるメニュー (新しいメニューや、
//!   SetMenuItemInfoA で最上段の項目を変えたメニュー) を並べる SetMenu・DrawMenuBar は最後のエラーを 0 にし、他は
//!   変えない。どちらも TRUE。
//!
//! 測っていない使い方 (無いウィンドウ、別のスレッドのウィンドウ、見えるウィンドウ、枠を測っていない様式 (子の
//! ウィンドウなど)、プロセスで SetMenu より前の DrawMenuBar) は `Unsupported`。

use super::Hwnd;
use super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::menu::{INIT_RESULT, WM_UAHINITMENU, WindowMenu};
use super::seq::{self, Check, Done, Param, Send, Step, WindowPos};
use crate::end::End;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// ウィンドウのメニューを替える関数。
pub static APIS: [Api; 2] = [
    api!("user32", "SetMenu", set_menu, 2),
    api!("user32", "DrawMenuBar", draw_menu_bar, 1),
];

/// WM_NCCALCSIZE。
const WM_NCCALCSIZE: u32 = 0x0083;
/// 枠を変える SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)。
const SWP_FRAME: u32 = 0x0037;
/// 隠れたウィンドウの WM_WINDOWPOSCHANGED に足す旗 (SWP_NOREDRAW)。
const SWP_NOREDRAW: u32 = 0x0008;
/// WM_NCCALCSIZE の WINDOWPOS の旗 (クライアントが変わっても SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE が付く。Windows 実機
/// guest/setmenu.golden の pos_flags)。
const SWP_CALC: u32 = SWP_FRAME | SWP_NOREDRAW | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// 枠を変える列を始めるウィンドウを確かめる。
///
/// # 契約
/// - 前: なし
/// - 拒む: 無いウィンドウ、別のスレッドのウィンドウ、見えるウィンドウ、枠を測っていない様式 (子のウィンドウなど。[`super::frame::window_insets`]) なら `End`
/// - 後: 列を始められる
/// - 失敗: 何も変えない
fn framable(win: &Windows, api: &'static str, at: At, hwnd: u32) -> Result<(), End> {
    let window = win.user.window(hwnd).ok_or(unsupported(api, "無いウィンドウ"))?;
    if window.thread != at.thread {
        return Err(unsupported(api, "別のスレッドのウィンドウ"));
    }
    if window.visible {
        return Err(unsupported(api, "見えるウィンドウ"));
    }
    super::frame::window_insets(api, window)?;
    Ok(())
}

/// 枠を変える列 (WM_WINDOWPOSCHANGING・WM_NCCALCSIZE・WM_WINDOWPOSCHANGED と、メニューがあれば WM_UAHINITMENU) を始める。
///
/// # 契約
/// - 前: [`framable`] が通ったウィンドウ
/// - 拒む: 列を処理できなければ `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 移す先を今の長方形にし、Windows と同じ順の列を始める。送り終えたら `done` @test(sake::setmenu setmenu::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 移す先を覚えた後で列を始める途中で止まる
fn frame_changed(win: &mut Windows, env: &mut Env<'_>, at: At, hwnd: Hwnd, done: Done) -> Result<Reply, End> {
    let window = win.user.window(hwnd.0).ok_or(crate::win::state("枠を変えるウィンドウが無い"))?;
    let (rect, client, menu) = (window.window, window.client, window.menu.is_some());
    win.user.placing.insert(hwnd, rect);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd, message, wparam, lparam, check });
    let mut steps = vec![
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after: 0, rect: [0; 4], flags: SWP_FRAME }), Check::Nothing),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: 0, flags: SWP_CALC }, Check::Framed(hwnd)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Framed { hwnd, client, flags: SWP_FRAME | SWP_NOREDRAW }, Check::Nothing),
    ];
    if menu {
        steps.push(send(WM_UAHINITMENU, Param::Value(0), Param::MenuInit(hwnd), Check::Equals(INIT_RESULT)));
    }
    seq::run(win, env, at.thread, steps, done)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`framable`] の拒むウィンドウ、kome の失敗なら `End`
/// - 後: メニューでないハンドルは何も送らずに ERROR_INVALID_MENU_HANDLE で FALSE。他はウィンドウのメニューを替え (外したメニューは壊さない)、枠を変える列を始めて TRUE。プロセスで最初の SetMenu と、計っていない最上段の項目のあるメニューを付けるときは最後のエラーを 0 にする @test(sake::setmenu setmenu::the_default_host_matches_windows) @test(sake::setmenuerr setmenuerr::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — メニューを替えた後で列を始める途中で止まる
/// - 順序: メニューを替えてから列を始める (WM_NCCALCSIZE は新しいメニューで並べる)
fn set_menu(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, menu]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "SetMenu";
    framable(win, API, at, hwnd)?;
    let fresh = match menu {
        0 => false,
        handle => match win.user.menus.unmeasured(handle) {
            Some(fresh) => fresh,
            None => return win.fail(env, at.thread, WinError::INVALID_MENU_HANDLE, FALSE),
        },
    };
    let first = !win.user.menus.set_once;
    win.user.menus.set_once = true;
    let handle = Hwnd(hwnd);
    if let Some(window) = win.user.windows.get_mut(&handle) {
        window.menu = (menu != 0).then(|| WindowMenu { handle: menu, items: Vec::new() });
    }
    let done = if first || fresh { Done::Succeeded(TRUE) } else { Done::Value(TRUE) };
    frame_changed(win, env, at, handle, done)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`framable`] の拒むウィンドウ、プロセスで SetMenu より前の呼び出しなら `End`
/// - 後: 枠を変える列を始めて TRUE。計っていない最上段の項目があれば最後のエラーを 0 にし、無ければ変えない @test(sake::setmenu setmenu::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 列を始める途中で止まる
fn draw_menu_bar(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "DrawMenuBar";
    framable(win, API, at, hwnd)?;
    if !win.user.menus.set_once {
        return Err(unsupported(API, "プロセスで SetMenu より前の DrawMenuBar"));
    }
    let fresh = win.user.window(hwnd).and_then(|window| window.menu.as_ref()).and_then(|menu| win.user.menus.unmeasured(menu.handle)).unwrap_or(false);
    frame_changed(win, env, at, Hwnd(hwnd), if fresh { Done::Succeeded(TRUE) } else { Done::Value(TRUE) })
}
