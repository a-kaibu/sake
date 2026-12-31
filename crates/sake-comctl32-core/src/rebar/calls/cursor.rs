//! 帯の WM_SETCURSOR (Windows 実機 guest/rebarshow.golden・rebarshow6.golden の around)。
//!
//! 親へ同じ WM_SETCURSOR を送り、親の答えが 0 なら矢印のカーソルにする。どちらも TRUE で答える。

use sake_save::Save;
use sake_winapi::args::Hwnd;

use super::{Function, Next, Procedure, Request, Seen, Told, ask, done, lacking, mismatched};

const WM_SETCURSOR: u32 = 0x0020;
const IDC_ARROW: u32 = 32512;
const TRUE: u32 = 1;

/// WM_SETCURSOR の途中の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Cursor {
    /// 帯の親を尋ねた。値は wParam と lParam。
    Asking(u32, u32),
    /// 親が答えた。
    Answered,
    /// 矢印のカーソルを引いた。
    Loaded,
    /// カーソルを替えた。
    Set,
}

/// WM_SETCURSOR。
///
/// # 契約
/// - 後: 親を尋ねる問い @test(sake::guests rebarshow::the_default_host_matches_windows)
pub(super) const fn start(hwnd: Hwnd, wparam: u32, lparam: u32) -> Procedure {
    ask(Request::Seen(hwnd), Next::Cursor(Cursor::Asking(wparam, lparam)))
}

/// 途中の一手。
///
/// # 契約
/// - 拒む: 親の無い帯
/// - 後: 親へ送り、親が 0 なら矢印にして TRUE @test(sake::guests rebarshow::the_default_host_matches_windows) @test(sake::guests rebarshow6::the_default_host_matches_windows)
pub(super) fn step(cursor: Cursor, reply: Told) -> Procedure {
    let next = |cursor| Next::Cursor(cursor);
    match (cursor, reply) {
        (Cursor::Asking(wparam, lparam), Told::Seen(seen)) => {
            let Seen { parent, .. } = seen.ok_or_else(lacking)?;
            ask(Request::Call(Function::Send, vec![parent.0, WM_SETCURSOR, wparam, lparam]), next(Cursor::Answered))
        }
        (Cursor::Answered, Told::Value(0)) => ask(Request::Call(Function::LoadCursor, vec![0, IDC_ARROW]), next(Cursor::Loaded)),
        (Cursor::Answered | Cursor::Set, Told::Value(_)) => done(TRUE),
        (Cursor::Loaded, Told::Value(arrow)) => ask(Request::Call(Function::SetCursor, vec![arrow]), next(Cursor::Set)),
        _ => Err(mismatched()),
    }
}
