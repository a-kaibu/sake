//! SetWindowPos・MoveWindow の旗と、呼び出しの形の判断。

#[cfg(kani)]
mod proofs;
mod route;
#[cfg(test)]
mod tests;

pub use route::{Activation, Asked, Framing, Raising, Route, Seen, Shown, Surface, route};

use crate::cases::User32Case;
use crate::styles::{WS_CAPTION, WS_POPUP, hidden, is_captioned_popup};
use crate::restyle::WS_CHILD;

/// SWP_NOSIZE。
pub const SWP_NOSIZE: u32 = 0x0001;
/// SWP_NOMOVE。
pub const SWP_NOMOVE: u32 = 0x0002;
/// SWP_NOZORDER。
pub const SWP_NOZORDER: u32 = 0x0004;
/// SWP_NOREDRAW。
pub const SWP_NOREDRAW: u32 = 0x0008;
/// SWP_NOACTIVATE。
pub const SWP_NOACTIVATE: u32 = 0x0010;
/// SWP_SHOWWINDOW。
pub const SWP_SHOWWINDOW: u32 = 0x0040;
/// SWP_NOCOPYBITS。
pub const SWP_NOCOPYBITS: u32 = 0x0100;
/// SWP_NOCLIENTSIZE (WINDOWPOS の flags の、クライアントの大きさが変わらない印)。
pub const SWP_NOCLIENTSIZE: u32 = 0x0800;
/// SWP_NOCLIENTMOVE (WINDOWPOS の flags の、クライアントの位置が変わらない印)。
pub const SWP_NOCLIENTMOVE: u32 = 0x1000;
/// SWP_NOSIZE | SWP_SHOWWINDOW (DXUT がウィンドウを見せる旗)。
pub const SHOW_KEEP_SIZE: u32 = SWP_NOSIZE | SWP_SHOWWINDOW;
/// MoveWindow の WM_WINDOWPOSCHANGING の旗 (SWP_NOZORDER | SWP_NOACTIVATE。Windows 実機 guest/movewin.golden)。
pub const MOVE_FLAGS: u32 = SWP_NOZORDER | SWP_NOACTIVATE;
/// 隠れたウィンドウを動かした WM_WINDOWPOSCHANGED の旗 (MOVE_FLAGS に SWP_NOREDRAW)。
pub const MOVED_HIDDEN: u32 = MOVE_FLAGS | SWP_NOREDRAW;
/// 活性にせずに見せる SetWindowPos の旗。
pub const SHOW_QUIET: u32 = SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW;

/// SWP_NOZORDER | SWP_DRAWFRAME の形 (枠を描き直して置く)。
pub const PLACE_FRAMED: u32 = SWP_NOZORDER | 0x0020;
/// 大きさを見ない [`MOVE_FLAGS`] (位置だけを変える)。
pub const SPOT_FLAGS: u32 = MOVE_FLAGS | SWP_NOSIZE;
/// 位置を見ない [`MOVE_FLAGS`] (大きさだけを変える)。
pub const SIZE_FLAGS: u32 = MOVE_FLAGS | SWP_NOMOVE;
/// 位置も大きさも変えない [`SIZE_FLAGS`]。
pub const STAY_FLAGS: u32 = SIZE_FLAGS | SWP_NOSIZE;
/// 大きさを変えずに隠れたウィンドウを滑らせる旗 (Unity 5.6。guest/unitywin.golden)。
pub const SLIDE_FLAGS: u32 = MOVE_FLAGS | SWP_NOSIZE | SWP_NOREDRAW;
/// 隠れたウィンドウを見せる旗。
pub const REVEAL_FLAGS: u32 = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOCOPYBITS;
/// 位置も大きさも活性も変えない旗。
pub const SWP_ORDER_ONLY: u32 = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE;
/// HWND_TOP。
pub const HWND_TOP: u32 = 0;
/// HWND_TOPMOST。
pub const HWND_TOPMOST: u32 = 0xFFFF_FFFF;
/// HWND_NOTOPMOST。
pub const HWND_NOTOPMOST: u32 = 0xFFFF_FFFE;

/// 旗 0 の SetWindowPos の後ろの窓。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// HWND_NOTOPMOST。
    NoTopmost,
    /// HWND_TOPMOST。
    Topmost,
}

impl Order {
    /// 後ろの窓 `after` の並べ方。
    ///
    /// # 契約
    /// - 拒む: HWND_NOTOPMOST と HWND_TOPMOST の他は `None`
    /// - 後: HWND_NOTOPMOST と HWND_TOPMOST はその並べ方 @kani(user_hidden_order)
    #[must_use]
    pub const fn of(after: u32) -> Option<Self> {
        match after {
            HWND_NOTOPMOST => Some(Self::NoTopmost),
            HWND_TOPMOST => Some(Self::Topmost),
            _ => None,
        }
    }
}

/// ウィンドウが見えるか、見えて活性か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// 隠れている。
    Hidden,
    /// 見えるが活性でない。
    Inactive,
    /// 見えて活性。
    Active,
}

/// 隠れた重なるウィンドウへの SetWindowPos(HWND_NOTOPMOST) の形 (DXUT。Windows 実機 guest/dxutwin.golden の move と show)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HiddenPlace {
    /// 旗 0: 置いて活性にする (隠れたまま)。
    Activated,
    /// SWP_NOSIZE | SWP_SHOWWINDOW: 活性のウィンドウを見せる。
    Shown,
}

/// SetWindowPos(HWND_NOTOPMOST) の旗の、隠れた重なるウィンドウに測った形。測っていない旗は `None`。
#[must_use]
pub const fn hidden_shape(flags: u32) -> Option<HiddenPlace> {
    match flags {
        0 => Some(HiddenPlace::Activated),
        SHOW_KEEP_SIZE => Some(HiddenPlace::Shown),
        _ => None,
    }
}

/// SetWindowPos の SWP_NOZORDER で動かすウィンドウの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Popup {
    /// 見えるか、活性か。
    pub presence: Presence,
    /// 様式。
    pub style: u32,
    /// メニューがあるか。
    pub menu: bool,
    /// クライアントの大きさが 0 か。
    pub client_empty: bool,
    /// 移す先が今の長方形と同じか。
    pub unchanged: bool,
}

/// SetWindowPos の SWP_NOZORDER で見えるポップアップを動かす形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShownMove {
    /// 今の長方形と同じ: WM_WINDOWPOSCHANGING だけを送り、最後のエラーは変えない。
    Same,
    /// 新しい長方形に置く。
    Placed,
}

/// SetWindowPos の SWP_NOZORDER で動かせると測ったウィンドウか: 見えて活性の、題名の欄がありメニューの無いポップアップを、
/// クライアントの大きさが 0 のまま初めて置く形と、置いた後に今の長方形と同じ長方形へもう一度置く形 (体験版 f5b8。Windows 実機
/// guest/swpmove.golden の pos・pos2・pos3)。
///
/// # Errors
///
/// 隠れた、題名の欄の無いかポップアップでないかメニューのある、長方形を変えるのにクライアントの大きさが 0 でない、同じ長方形なのに
/// クライアントの大きさが 0、活性でないなら、その場合。
pub const fn shown_move_case(Popup { presence, style, menu, client_empty, unchanged }: Popup) -> Result<ShownMove, User32Case> {
    if matches!(presence, Presence::Hidden) {
        return Err(User32Case::PosMoveHidden);
    }
    if style & WS_CAPTION != WS_CAPTION || style & (WS_POPUP | WS_CHILD) != WS_POPUP || menu {
        return Err(User32Case::PosMoveOtherStyle);
    }
    match (unchanged, client_empty) {
        (false, false) => return Err(User32Case::PosMoveDrawnClient),
        (true, true) => return Err(User32Case::PosSameEmptyClient),
        (false, true) | (true, false) => {}
    }
    if matches!(presence, Presence::Inactive) {
        return Err(User32Case::PosMoveInactive);
    }
    Ok(if unchanged { ShownMove::Same } else { ShownMove::Placed })
}

/// ウィンドウの長方形の変わり方と、送る WINDOWPOS の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relocation {
    /// 変わらない: 他には何も送らない。
    Same,
    /// 位置だけが変わる: WM_NCCALCSIZE を送らずに WM_WINDOWPOSCHANGED (旗 `placed`)。
    Moved {
        /// WM_WINDOWPOSCHANGED の旗。
        placed: u32,
    },
    /// 大きさが変わる: WM_NCCALCSIZE (旗 `calc`) と WM_WINDOWPOSCHANGED (旗 `placed` に、変わらなかったクライアントの旗)。
    Sized {
        /// WM_NCCALCSIZE の WINDOWPOS の旗。
        calc: u32,
        /// WM_WINDOWPOSCHANGED の旗。
        placed: u32,
    },
}

/// ウィンドウの長方形の何が変わるか。`base` は隠れたウィンドウなら [`MOVED_HIDDEN`]、見えるウィンドウなら [`MOVE_FLAGS`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rewrite {
    /// 足す前の旗。
    pub base: u32,
    /// 位置が変わるか。
    pub moved: bool,
    /// 大きさが変わるか。
    pub sized: bool,
}

/// 位置と大きさのどちらを変えるかから、変わり方と旗。
///
/// WM_WINDOWPOSCHANGED の旗は `base` に、大きさが変わらなければ SWP_NOSIZE と
/// SWP_NOCLIENTSIZE、位置が変わらなければ SWP_NOMOVE を足す。WM_NCCALCSIZE の旗はその旗に SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE を
/// 足す (Windows 実機 guest/flatsb.golden の place・guest/formmove.golden)。
#[must_use]
pub const fn relocation(Rewrite { base, moved, sized }: Rewrite) -> Relocation {
    match (moved, sized) {
        (false, false) => Relocation::Same,
        (true, false) => Relocation::Moved { placed: base | SWP_NOSIZE | SWP_NOCLIENTSIZE },
        (false, true) => {
            let placed = base | SWP_NOMOVE;
            Relocation::Sized { calc: placed | SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE, placed }
        }
        (true, true) => Relocation::Sized { calc: base | SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE, placed: base },
    }
}

/// 活性にせずに見せる SetWindowPos ([`SHOW_QUIET`]) の相手の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quiet {
    /// 様式。
    pub style: u32,
    /// メニューがあるか。
    pub menu: bool,
    /// ウィンドウの大きさが 0 か。
    pub empty: bool,
    /// 他に見えるウィンドウが無いか。
    pub alone: bool,
}

/// 活性にせずに見せる形で測ったウィンドウか。
///
/// 題名の欄がありメニューの無い、大きさ 0 のポップアップで、他に見えるウィンドウが無い。
///
/// # Errors
///
/// 題名の欄の無いかポップアップでないかメニューのあるウィンドウ、大きさのあるウィンドウ、他に見えるウィンドウがあるときは、その場合。
pub const fn quiet_show_case(Quiet { style, menu, empty, alone }: Quiet) -> Result<(), User32Case> {
    if !is_captioned_popup(hidden(style)) || menu {
        return Err(User32Case::QuietShowOtherStyle);
    }
    if !empty {
        return Err(User32Case::QuietShowWithArea);
    }
    if !alone {
        return Err(User32Case::QuietShowAmongVisible);
    }
    Ok(())
}
