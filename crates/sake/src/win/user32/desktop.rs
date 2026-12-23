//! デスクトップのウィンドウ (user32 の `GetDesktopWindow`)。
//!
//! Windows 実機 (guest/desktopwin.golden) で測った: GetDesktopWindow は全てのプロセスに同じハンドル (CI の実機で
//! 0x0001000C) を返し、最後のエラーは変えず、プロセスで一度だけの準備 (最初の GetSystemMetrics) も済ませない。
//! IsWindow は真、GetWindowRect と GetClientRect は画面の全体 (0,0)-(SM_CXSCREEN,SM_CYSCREEN)、様式は
//! WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN、拡張の様式は 0。
//!
//! デスクトップはプロセスのウィンドウの表に入れない (EnumWindows・FindWindowA・メッセージの送り先にならない)。
//! 表のウィンドウのハンドルは [`DESKTOP`] を飛ばして作る ([`super::User::take_hwnd`])。

#[cfg(kani)]
mod proofs;

use std::collections::BTreeMap;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::run::Screen;
use crate::win::user32::Rect;

/// 関数の表。
pub static APIS: [Api; 1] = [
    api!(User32, "GetDesktopWindow", get_desktop_window, crate::win::api::FirstUse::CALLED),
];

/// デスクトップのウィンドウのハンドル (CI の Windows 実機の値)。
pub const DESKTOP: u32 = 0x0001_000C;
/// デスクトップの様式 (WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN)。
pub(super) const DESKTOP_STYLE: u32 = 0x9600_0000;
/// デスクトップのクラスの名前 (番号 32769)。
pub(super) const DESKTOP_CLASS: &[u8] = b"#32769";
/// デスクトップのクラスのアトム。
pub(super) const DESKTOP_ATOM: u32 = 0x8001;
/// GetWindowInfo が見せるデスクトップの拡張の様式 (GWL_EXSTYLE は 0、guest/deskinfo.golden)。
pub(super) const DESKTOP_INFO_EX_STYLE: u32 = 0xE000_0800;
/// 最初のウィンドウのハンドル。
const FIRST_HWND: u32 = 0x0001_0002;
/// GWL_STYLE。
const GWL_STYLE: u32 = (-16i32).cast_unsigned();
/// GWL_EXSTYLE。
const GWL_EXSTYLE: u32 = (-20i32).cast_unsigned();

/// 画面 `screen` のデスクトップの長方形 (画面の全体、ウィンドウとクライアントで同じ)。
///
/// # 契約
/// - 後: (0,0)-(SM_CXSCREEN,SM_CYSCREEN) (guest/desktopwin.golden の window・client) @test(sake::guests desktopwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画面の種類ごとに決まった値を返すだけ
#[flux_rs::sig(fn(Screen) -> Rect)]
#[must_use]
pub const fn desktop_rect(screen: Screen) -> Rect {
    let (right, bottom) = screen.size();
    Rect { left: 0, top: 0, right, bottom }
}

/// デスクトップの GetWindowLongA の番号 `index` の値。
///
/// # 契約
/// - 拒む: GWL_STYLE・GWL_EXSTYLE の他 (Windows で測っていない) は `None`
/// - 後: GWL_STYLE は WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN、GWL_EXSTYLE は 0 @kani(user_desktop_longs)
///
/// 篩型で絞らない: 番号はどの値でも (表と比べるだけ)
#[flux_rs::sig(fn(u32) -> Option<u32>)]
#[must_use]
pub const fn desktop_long(index: u32) -> Option<u32> {
    match index {
        GWL_STYLE => Some(DESKTOP_STYLE),
        GWL_EXSTYLE => Some(0),
        _ => None,
    }
}

/// `GetDesktopWindow()`。
///
/// # 契約
/// - 拒む: なし
/// - 後: [`DESKTOP`] を返す。最後のエラーは変えない @test(sake::guests desktopwin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
const fn get_desktop_window(_ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(DESKTOP))
}

/// 次に作るウィンドウのハンドルの覚え `next` (0 は始め) から、渡すハンドルと次の覚え。
///
/// # 契約
/// - 拒む: 32 ビットを超えれば `None`
/// - 後: 0x0001_0002 から 2 ずつで、デスクトップ ([`DESKTOP`]) は飛ばす。次の覚えは渡すハンドルより大きい @kani(user_desktop_longs)
///
/// 篩型で絞らない: 覚えはどの値でも (足すだけ)
#[flux_rs::sig(fn(u32) -> Option<(u32, u32)>)]
pub(super) const fn next_window_handle(next: u32) -> Option<(u32, u32)> {
    let hwnd = if next == 0 { FIRST_HWND } else { next };
    let hwnd = if hwnd == DESKTOP {
        match hwnd.checked_add(2) {
            Some(skipped) => skipped,
            None => return None,
        }
    } else {
        hwnd
    };
    match hwnd.checked_add(2) {
        Some(after) => Some((hwnd, after)),
        None => None,
    }
}

impl User {
    /// 画面 `screen` の、クラスもウィンドウも無い状態。
    ///
    /// # 契約
    /// - 後: 画面の大きさのほかは空の状態 @test(the_gui_scenario_matches_windows)
    ///
    /// 篩型で絞らない: 画面の種類はどれでも (持つだけ)
    #[must_use]
    #[flux_rs::spec(fn(crate::run::Screen) -> User)]
    pub fn new(screen: crate::run::Screen) -> User {
        User {
            local: super::Local::default(),
            messages: BTreeMap::new(),
            clipboard: super::clipboard::board::Board::default(),
            windows: BTreeMap::new(),
            raw_inputs: BTreeMap::new(),
            queues: super::Queues::default(),
            msgwaits: BTreeMap::new(),
            sending: BTreeMap::new(),
            timers: Vec::new(),
            creating: BTreeMap::new(),
            dialogs: BTreeMap::new(),
            openings: BTreeMap::new(),
            desktop: super::input::Desktop::new(screen),
            sequences: BTreeMap::new(),
            dcs: super::paint::Dcs::default(),
            placing: BTreeMap::new(),
            style_hidden: super::place::style::StyleHidden::default(),
            exposed: BTreeMap::new(),
            derived: BTreeMap::new(),
            cursors: super::cursor::Cursors::default(),
            touches: BTreeMap::new(),
            accels: super::accel::Accels::default(),
            menus: super::menu::Menus::default(),
            enumerations: BTreeMap::new(),
            blinks: BTreeMap::new(),
            raws: BTreeMap::new(),
            pages: super::page::Pages::default(),
            ime: super::ime::Switches::default(),
            ime_windows: super::imewnd::ImeWindows::default(),
            quiet: super::peek::Quiet::default(),
            refresh: super::refresh::Refresh::default(),
            carets: super::caret::Carets::default(),
            next_atom: 0,
            next_hwnd: 0,
            next_thread_timer: 0,
            next_order: 0,
            access: super::accesskeys::AccessKeys::default(),
            station: super::station::Handed::default(),
        }
    }
}
