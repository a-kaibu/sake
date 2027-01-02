//! TranslateAcceleratorA・TranslateAcceleratorW。キーのメッセージを表の行に合わせ、合えばウィンドウへ WM_COMMAND か WM_SYSCOMMAND を
//! 送る。
//!
//! Windows 実機 (guest/translateaccel.golden・accelkeys.golden・accelansi.golden・accelinit.golden、日本語版は accelkeys.ja-golden・
//! accelansi.ja-golden) で測った: WM_KEYDOWN・WM_SYSKEYDOWN・WM_CHAR・WM_SYSCHAR の他は何も見ずに 0。次に、NULL のウィンドウは (表が NULL
//! でも消した表でも) 0。ここまで最後のエラーは変えない。次に、壊したウィンドウは ERROR_INVALID_WINDOW_HANDLE、表でない値は
//! ERROR_INVALID_ACCEL_HANDLE で 0。

use sake_winapi::encoding::{Letters, Encoding};
use core::marker::PhantomData;

use kome::ThreadId;
use sake_core::end::{Broken, Case};
use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;
use sake_winapi::args::{Haccel, Hwnd, Ansi, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::MsgAt;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::Accels;
use super::keys::{Input, first_match, typed, typed_bytes};
use super::route::{FROM_ACCELERATOR, Lost, Route, WM_COMMAND, WM_INITMENU, place, searches_system_menu};
use super::{FALT, FCONTROL, FSHIFT};
use crate::cases::User32Case;
use crate::keys::{Keys, VK_CONTROL, VK_MENU, VK_SHIFT};
use crate::menu::Menus;
use crate::message::{Msg, narrow};
use crate::stray::{Strays, missing};
use crate::styles::WS_MINIMIZE;
use crate::windowmenu::WindowMenus;
use crate::windows::Windows;

/// WM_KEYDOWN。
use crate::wm::WM_KEYDOWN;
/// WM_CHAR。
use crate::wm::WM_CHAR;
/// WM_SYSKEYDOWN。
use crate::wm::WM_SYSKEYDOWN;
/// WM_SYSCHAR。
const WM_SYSCHAR: u32 = 0x0106;

sake_core::cases! {
    /// TranslateAccelerator の、扱わない使い方。
    AcceleratorCase {
        WideWParam = "32 ビットに収まらない wParam のキーのメッセージのアクセラレータ",
    }
}

/// TranslateAccelerator の借りる状態。
pub struct Translating<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// メニューの表。
    pub menus: &'a Menus,
    /// ウィンドウのメニューの行。
    pub bars: &'a WindowMenus,
    /// アクセラレータの表。
    pub accels: &'a Accels,
    /// 呼んだスレッドのキーの状態 (列が無ければ `None`)。
    pub keys: Option<&'a Keys>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 機械の ANSI コードページ。
    pub pages: CodePage,
}

/// DLL にしかできないことの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccelAsk {
    /// ウィンドウ `hwnd` のシステムメニューを項目に持つメニュー (まだ無ければ作る)。
    SystemBar {
        /// ウィンドウ。
        hwnd: Hwnd,
    },
    /// ウィンドウ `hwnd` へ `message` を送る列を始め、終われば 1。`route` があれば、送った後にメニューの段へ進む。
    Run {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// メッセージ。
        message: u32,
        /// wParam。
        wparam: u32,
        /// メニューの行き先。
        route: Option<Route>,
    },
}

impl Ask for AccelAsk {
    type Reply = u32;
}

/// システムメニューを尋ねた。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Searching {
    /// ウィンドウ。
    hwnd: Hwnd,
    /// 番号。
    cmd: u16,
}

/// 合い方の文字の読み方 (`L` は W 版)。
pub struct Translate<L>(PhantomData<L>);
/// TranslateAcceleratorA。
pub type TranslateAcceleratorA = Translate<Ansi>;
/// TranslateAcceleratorW。
pub type TranslateAcceleratorW = Translate<Wide>;

/// 行き先を決められない訳の止まり方。
pub(crate) fn lost(lost: Lost) -> Halt {
    match lost {
        Lost::Destroyed => Halt::Refused(Case::from(User32Case::DestroyedWindowMenu)),
        Lost::TooMany => Halt::Refused(Case::from(User32Case::TooManyItems)),
        Lost::Orphan => Halt::Broken(Broken::State("最上段のポップアップに見つからない項目")),
    }
}

/// メニュー `menu` の番号 `cmd` の行き先。
fn found(state: &Translating<'_>, hwnd: Hwnd, cmd: u16, (menu, system): (u32, bool)) -> Result<Option<Route>, Halt> {
    Ok(place(state.menus, menu, cmd).map_err(lost)?.map(|position| Route { hwnd, cmd, menu, system, position }))
}

/// 行き先 `route` へ送る頼み。
///
/// # 契約
/// - 拒む: 行き先のある最小化したウィンドウ
/// - 後: 行き先が無ければ WM_COMMAND (MAKEWPARAM(番号, 1), 0)、あれば WM_INITMENU の後にメニューの段 @test(sake::guests translateaccel::the_default_host_matches_windows)
fn run(state: &Translating<'_>, hwnd: Hwnd, cmd: u16, route: Option<Route>) -> Result<Step<AccelAsk, Searching>, Halt> {
    let next = Searching { hwnd, cmd };
    let Some(route) = route else { return Ok(Step::Ask(AccelAsk::Run { hwnd, message: WM_COMMAND, wparam: FROM_ACCELERATOR | u32::from(cmd), route: None }, next)) };
    let minimized = state.windows.get(&hwnd).is_some_and(|window| window.style & WS_MINIMIZE != 0);
    if minimized {
        return Err(Halt::Refused(User32Case::MinimizedWindow.into()));
    }
    Ok(Step::Ask(AccelAsk::Run { hwnd, message: WM_INITMENU, wparam: route.menu, route: Some(route) }, next))
}

/// `msg` のキーを表 `table` に合わせる。
///
/// # 契約
/// - 拒む: 読めない MSG、他のスレッドのウィンドウ、メニューに番号のある最小化したウィンドウ、壊されたメニュー
/// - 後: 答えと送るメッセージはモジュールの説明の通り @test(sake::guests translateaccel::the_default_host_matches_windows) @test(sake::guests accelkeys::the_default_host_matches_windows)
fn translate(mut state: Translating<'_>, encoding: Encoding, (hwnd, table, msg): (Hwnd, Haccel, MsgAt)) -> Result<Step<AccelAsk, Searching>, Halt> {
    let read = state.guest.read_vec(msg.at(), Msg::len(msg.width()));
    let bytes = refuse_fault(read, User32Case::UnreadableMsg)?;
    let posted = Msg::from_bytes(msg.width(), &bytes).ok_or(Halt::Broken(Broken::State("MSG の長さが違う")))?;
    let message = posted.message;
    if !matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR | WM_SYSCHAR) || hwnd.0 == 0 {
        return Ok(Step::Done(Answer::new(0)));
    }
    let wparam = narrow(posted.wparam).map_err(|_| Halt::Refused(AcceleratorCase::WideWParam.into()))?;
    let Some(window) = state.windows.get(&hwnd) else { return Ok(Step::Done(missing(&state.strays, hwnd, 0)?)) };
    let Some(rows) = state.accels.rows(table.0) else { return Ok(Step::Done(Answer::fail(WinError::INVALID_ACCEL_HANDLE, 0))) };
    let input = match message {
        WM_KEYDOWN | WM_SYSKEYDOWN => Some(Input::Virtual(wparam)),
        _ if encoding == Encoding::Wide => Some(Input::Char(wparam)),
        _ => typed_bytes(state.pages, wparam, message == WM_SYSCHAR).map(|bytes| Input::Char(typed(state.pages, bytes))),
    };
    let mut held = 0;
    for (vk, flag) in [(VK_SHIFT, FSHIFT), (VK_CONTROL, FCONTROL), (VK_MENU, FALT)] {
        if state.keys.is_some_and(|keys| keys.down(vk)) {
            held |= flag;
        }
    }
    let Some(cmd) = input.and_then(|input| first_match(rows, input, held)) else { return Ok(Step::Done(Answer::new(0))) };
    if window.thread != state.thread {
        return Err(Halt::Refused(User32Case::OtherThreadsWindow.into()));
    }
    if cmd == 0 {
        return run(&state, hwnd, cmd, None);
    }
    let searched = searches_system_menu(state.menus.system_of(hwnd).is_some(), window.style, cmd);
    if let Some(menu) = state.bars.handle(hwnd)
        && let Some(route) = found(&state, hwnd, cmd, (menu, false))?
    {
        return run(&state, hwnd, cmd, Some(route));
    }
    if searched {
        return Ok(Step::Ask(AccelAsk::SystemBar { hwnd }, Searching { hwnd, cmd }));
    }
    run(&state, hwnd, cmd, None)
}

impl<L: Letters> Operation for Translate<L> {
    type Args = (Hwnd, Haccel, MsgAt);
    type State<'a> = Translating<'a>;
    type Ask = AccelAsk;
    type Next = Searching;

    fn start(state: Translating<'_>, args: Self::Args) -> Result<Step<AccelAsk, Searching>, Halt> {
        translate(state, L::ENCODING, args)
    }

    fn resume(state: Translating<'_>, Searching { hwnd, cmd }: Searching, menu: u32) -> Result<Step<AccelAsk, Searching>, Halt> {
        let route = found(&state, hwnd, cmd, (menu, true))?;
        run(&state, hwnd, cmd, route)
    }
}

#[cfg(test)]
mod tests;
