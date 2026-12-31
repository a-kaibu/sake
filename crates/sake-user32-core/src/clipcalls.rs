//! クリップボードを開いた後の操作: 閉じる・空にする・置く・取る・見る窓の鎖。ゲストの手続きへ送ることと、Global のメモリと投函は頼みにする。
//!
//! Windows 実機 (guest/clipboard.golden・clipboard2.golden) で測った規則:
//! - 開いたスレッドだけが閉じる・空にする・置く・取る (他は ERROR_CLIPBOARD_NOT_OPEN)。
//! - 空にすると前の持ち主に WM_DESTROYCLIPBOARD を送り、開いた窓が持ち主になる。
//! - 閉じるときに中身が変わっていれば、見る窓に WM_DRAWCLIPBOARD を送り、知らせる窓に WM_CLIPBOARDUPDATE を投函する。

use kome::ThreadId;
use sake_core::end::{Broken, Case};
use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Ask, Halt};

use crate::cases::User32Case;
use crate::clipboard::{Board, Notice, Process};
use crate::stray::Strays;
use crate::windows::Windows;

pub mod cases;
pub mod chain;
mod convert;
pub mod data;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod dst;

/// ERROR_CLIPBOARD_NOT_OPEN
const NOT_OPEN: WinError = WinError::code::<1418>();
/// WM_RENDERFORMAT。
pub const WM_RENDERFORMAT: u32 = 0x0305;
/// WM_RENDERALLFORMATS。
pub const WM_RENDERALLFORMATS: u32 = 0x0306;
/// WM_DESTROYCLIPBOARD。
pub const WM_DESTROYCLIPBOARD: u32 = 0x0307;
/// WM_DRAWCLIPBOARD。
pub const WM_DRAWCLIPBOARD: u32 = 0x0308;
/// WM_CHANGECBCHAIN。
pub const WM_CHANGECBCHAIN: u32 = 0x030D;
/// WM_CLIPBOARDUPDATE。
pub const WM_CLIPBOARDUPDATE: u32 = 0x031D;

/// クリップボードの操作の借りる状態。
pub struct Clip<'a> {
    /// クリップボード。
    pub board: &'a mut Board<ThreadId, Hwnd>,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだプロセス。
    pub process: Process,
    /// 機械の ANSI コードページ。
    pub machine: CodePage,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// DLL にしかできないことの頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipAsk {
    /// 呼んだスレッドのウィンドウ `to` の手続きを呼ぶ。
    Send {
        /// 送り先。
        to: Hwnd,
        /// メッセージ。
        message: u32,
        /// wParam。
        wparam: u32,
        /// lParam。
        lparam: u32,
    },
    /// 知らせる窓へ WM_CLIPBOARDUPDATE を投函する。
    Post(Notice<Hwnd>),
    /// Global のブロックを解放する。
    Free {
        /// ブロックの手。
        handle: u32,
    },
    /// Global のブロックの番地と中身を読む。
    Read {
        /// ブロックの手。
        handle: u32,
    },
    /// Global のブロックは動かせるか。
    Moveable {
        /// ブロックの手。
        handle: u32,
    },
    /// 中身が `bytes` の Global のブロックを作る。
    Make {
        /// 中身。
        bytes: Vec<u8>,
    },
}

/// Global のブロックの番地と中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Block {
    /// 中身の番地。
    pub at: u32,
    /// 中身。
    pub bytes: Vec<u8>,
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipReply {
    /// 手続きの答え。
    Value(u32),
    /// 投函と解放が済んだ。
    Done,
    /// 読んだブロック。
    Block(Block),
    /// 動かせるか。
    Moveable(bool),
    /// 作ったブロックの手 (作れなければ `None`)。
    Made(Option<u32>),
}

impl Ask for ClipAsk {
    type Reply = ClipReply;
}

/// 頼みと違う答えが届いた。
const fn wrong_reply<T>() -> Result<T, Halt> {
    Err(Halt::Broken(Broken::State("クリップボードの頼みと違う答え")))
}

/// 呼んだスレッドが開いているか。
fn opened(clip: &Clip<'_>) -> bool {
    clip.board.opened_by(clip.thread)
}

/// 呼んだスレッドのウィンドウ `to` へ送る頼み。
///
/// # 契約
/// - 拒む: 別のスレッドの窓。窓が無ければ内部の不変条件の違反
/// - 後: 送る頼み @test(sake::guests clipboard::the_default_host_matches_windows)
fn send(clip: &Clip<'_>, to: Hwnd, message: u32, (wparam, lparam): (u32, u32)) -> Result<ClipAsk, Halt> {
    let Some(window) = clip.windows.get(&to) else { return Err(Halt::Broken(Broken::State("クリップボードの窓が無い"))) };
    if window.thread != clip.thread {
        return Err(Halt::Refused(Case::from(User32Case::MessageToOtherThreadWindow)));
    }
    Ok(ClipAsk::Send { to, message, wparam, lparam })
}
