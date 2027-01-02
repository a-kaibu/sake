//! CreateWindowEx の判断: 親の指定が子を作るのか、持ち主になるウィンドウ、作成のメッセージの順。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::ancestry;
use crate::cases::User32Case;
use crate::styles::WS_POPUP;
use crate::restyle::WS_CHILD;
use crate::window::{DESKTOP, Life};
use crate::windows::Windows;
use kome::ThreadId;
use sake_save::Save;
use sake_winapi::args::Hwnd;

/// WM_CREATE を断る答え。
const REFUSE_CREATE: u32 = u32::MAX;

/// CreateWindowExA が送るメッセージ (送る順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum CreateStep {
    /// WM_GETMINMAXINFO (重なるウィンドウだけ。WM_NCCREATE の前に送る)。
    MinMax,
    /// WM_NCCREATE。
    NcCreate,
    /// WM_NCCALCSIZE。
    NcCalcSize,
    /// WM_CREATE。
    Create,
    /// WM_SIZE。
    Size,
    /// WM_MOVE。
    Move,
}

/// WM_SIZE と WM_MOVE を作成の中で送るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeMove {
    /// 作成の中で送る (ポップアップ)。
    Sent,
    /// 後で (初めて見せるときに) 送る。
    Pending,
}

/// 戻ったメッセージの次にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// 次のメッセージを送る。
    Send(CreateStep),
    /// 手続きが作成を断った。
    Refused,
    /// 作成を終える。
    Finished,
}

/// `step` の答え `result` の次 (Windows と同じ順: (WM_GETMINMAXINFO →) WM_NCCREATE → WM_NCCALCSIZE → WM_CREATE
/// (→ WM_SIZE → WM_MOVE))。
#[must_use]
pub const fn after(step: CreateStep, result: u32, size_move: SizeMove) -> After {
    match step {
        CreateStep::MinMax => After::Send(CreateStep::NcCreate),
        CreateStep::NcCreate if result == 0 => After::Refused,
        CreateStep::NcCreate => After::Send(CreateStep::NcCalcSize),
        CreateStep::NcCalcSize => After::Send(CreateStep::Create),
        CreateStep::Create if result == REFUSE_CREATE => After::Refused,
        CreateStep::Create => match size_move {
            SizeMove::Pending => After::Finished,
            SizeMove::Sent => After::Send(CreateStep::Size),
        },
        CreateStep::Size => After::Send(CreateStep::Move),
        CreateStep::Move => After::Finished,
    }
}

/// CreateWindowEx の親の引数が作るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parentage {
    /// 持ち主の無いウィンドウ。
    Unparented,
    /// 親か持ち主のあるウィンドウ。
    Parented,
}

/// 親の引数 `parent` と様式 `style` から。デスクトップを親にした重なるウィンドウは持ち主が無い (guest/widewin.golden)。
#[must_use]
pub const fn parentage(parent: Hwnd, style: u32) -> Parentage {
    if parent.0 == 0 || parent.0 == DESKTOP && style & (WS_POPUP | WS_CHILD) == 0 { Parentage::Unparented } else { Parentage::Parented }
}

/// CreateWindowExA に渡した持ち主 `parent` の、持ち主になるウィンドウ。呼んだスレッドの生きた (WM_CREATE の中の作成の途中も。
/// guest/themepop.golden) 親の無いウィンドウで、子を渡されれば一番上のウィンドウ。
///
/// # Errors
///
/// 無いウィンドウ・別のスレッドのウィンドウ・WM_NCCREATE の前か破棄の途中のウィンドウ (Windows で測っていない)。
pub fn owner_of(windows: &Windows, thread: ThreadId, parent: Hwnd) -> Result<Hwnd, User32Case> {
    let window = windows.get(&parent).ok_or(User32Case::MissingOwner)?;
    if window.thread != thread {
        return Err(User32Case::OtherThreadOwner);
    }
    let owner = ancestry::root(windows, parent);
    let root = windows.get(&owner).ok_or(User32Case::MissingOwner)?;
    match (window.life, root.life) {
        (Life::Alive | Life::Creating, Life::Alive | Life::Creating) => Ok(owner),
        (Life::Unborn | Life::Destroying | Life::Freeing, _) | (_, Life::Unborn | Life::Destroying | Life::Freeing) => Err(User32Case::OwnerNotAlive),
    }
}
