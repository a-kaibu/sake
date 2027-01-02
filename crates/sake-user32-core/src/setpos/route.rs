//! 自分のスレッドのトップレベルの窓への SetWindowPos の、後ろの窓と旗と窓の様子で決まる行き先。

#[cfg(test)]
mod tests;

use sake_winapi::args::Hwnd;

use super::{
    HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, HiddenPlace, MOVE_FLAGS, Order, PLACE_FRAMED, REVEAL_FLAGS, SHOW_QUIET, SIZE_FLAGS, SLIDE_FLAGS,
    SPOT_FLAGS, STAY_FLAGS, SWP_NOCOPYBITS, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_ORDER_ONLY, SWP_SHOWWINDOW, hidden_shape,
};
use crate::cases::User32Case;
use crate::dialog::end::SWP_HIDE;
use crate::styles::WS_POPUP;

/// 持ち主つきのフォームを手前にする旗 (SWP_NOSIZE | SWP_NOMOVE)。
const FORM_FRONT: u32 = SWP_NOSIZE | SWP_NOMOVE;

/// 呼び出しの後ろの窓と旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 後ろの窓。
    pub after: u32,
    /// 旗。
    pub flags: u32,
}

/// 窓が見えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// 見える。
    Visible,
    /// 隠れている。
    Hidden,
}

/// 窓の役。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// ダイアログ。
    Dialog,
    /// それ以外。
    Window,
}

/// クライアントの外に枠があるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framing {
    /// 枠がある。
    Framed,
    /// 長方形の全てがクライアント。
    Frameless,
}

/// デスクトップの活性の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    /// 前面の組の後ろにいる活性の窓がある。
    Behind,
    /// 他のアプリが前面。
    OtherAppFront,
    /// どちらでもない。
    Own,
}

/// 行き先を決める窓の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// 見えるか。
    pub shown: Shown,
    /// 役。
    pub surface: Surface,
    /// 様式。
    pub style: u32,
    /// 持ち主 (持ち主つきのとき)。
    pub owner: Option<Hwnd>,
    /// 枠。
    pub framing: Framing,
    /// 活性。
    pub activation: Activation,
}

/// HWND_TOP で持ち主へも知らせるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raising {
    /// SWP_NOACTIVATE がある。
    Quiet,
    /// 活性にする。
    Activating,
}

/// SetWindowPos の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// 枠を描き直して置く。
    PlaceFramed,
    /// 隠れたダイアログを動かす。
    MoveDialog,
    /// 旗 0 のポップアップを並べ直して置く。
    ReplacePopup(Order),
    /// SWP_NOZORDER で見える窓を置く。
    MoveShown,
    /// 見える窓の形を変える。
    Reshape,
    /// 隠れた窓を動かす (旗は見ている旗)。
    MoveHidden {
        /// [`MOVE_FLAGS`] か [`SLIDE_FLAGS`]。
        flags: u32,
    },
    /// 活性にせずに見せる。
    ShowQuiet,
    /// 後ろにいる組を手前にする。
    BringToTop(Raising),
    /// ダイアログを常に手前にする。
    MakeTopmost,
    /// 隠す。
    Hide,
    /// 持ち主つきのフォームを手前にする。
    RaiseForm {
        /// 持ち主。
        owner: Hwnd,
    },
    /// 隠れた窓を見せる。
    Reveal,
    /// 隠れた重なる窓を置くか、見せる。
    PlaceHidden(HiddenPlace),
    /// 大きさを変えて見せ、前面にせずに活性にする。
    ShowBehind,
}

/// 後ろの窓が HWND_NOTOPMOST の、隠れた窓の形。
const fn notopmost(flags: u32, seen: Seen) -> Result<Route, User32Case> {
    if flags == REVEAL_FLAGS {
        return Ok(Route::Reveal);
    }
    if let Some(shape) = hidden_shape(flags) {
        return Ok(Route::PlaceHidden(shape));
    }
    if flags != SWP_NOMOVE | SWP_NOCOPYBITS | SWP_SHOWWINDOW {
        return Err(User32Case::OtherSetWindowPosFlags);
    }
    if matches!(seen.shown, Shown::Visible) || matches!(seen.framing, Framing::Frameless) {
        return Err(User32Case::VisibleOrFrameless);
    }
    if !matches!(seen.activation, Activation::OtherAppFront) {
        return Err(User32Case::ForegroundOrActiveElsewhere);
    }
    Ok(Route::ShowBehind)
}

/// 旗が、形を決めるものの行き先。
const fn by_flags(flags: u32, shown: Shown) -> Option<Route> {
    match (flags, shown) {
        (SWP_NOZORDER, _) => Some(Route::MoveShown),
        (MOVE_FLAGS | SPOT_FLAGS | SIZE_FLAGS | STAY_FLAGS, Shown::Visible) => Some(Route::Reshape),
        (MOVE_FLAGS, Shown::Hidden) => Some(Route::MoveHidden { flags: MOVE_FLAGS }),
        (SLIDE_FLAGS, Shown::Hidden) => Some(Route::MoveHidden { flags: SLIDE_FLAGS }),
        (SHOW_QUIET, _) => Some(Route::ShowQuiet),
        _ => None,
    }
}

/// `asked` を `seen` の窓に行う道。上から順に、測った形を選ぶ。
///
/// # Errors
///
/// 測っていない後ろの窓か旗か窓の様子なら、その場合。
pub const fn route(Asked { after, flags }: Asked, seen: Seen) -> Result<Route, User32Case> {
    if flags == PLACE_FRAMED {
        return Ok(Route::PlaceFramed);
    }
    let sized_only = flags == SWP_NOZORDER | SWP_NOSIZE || after == HWND_TOP && flags == SWP_NOSIZE;
    if sized_only && matches!(seen.surface, Surface::Dialog) {
        return Ok(Route::MoveDialog);
    }
    // 題名の欄とメニューの行のあるポップアップ (体験版 4025) と、重なる窓 (DXUT) は、送る列が違う。
    if flags == 0 && seen.style & WS_POPUP != 0 && let Some(order) = Order::of(after) {
        return Ok(Route::ReplacePopup(order));
    }
    if let Some(found) = by_flags(flags, seen.shown) {
        return Ok(found);
    }
    // 前面の組のもう一番前の活性のフォームは、組の全てではなく持ち主だけへ知らせる。
    if after == HWND_TOP && matches!(seen.activation, Activation::Behind) && (flags == SWP_NOSIZE | SWP_NOMOVE || flags == SWP_ORDER_ONLY) {
        let raising = if flags == SWP_ORDER_ONLY { Raising::Quiet } else { Raising::Activating };
        return Ok(Route::BringToTop(raising));
    }
    if after == HWND_TOPMOST && flags == SWP_ORDER_ONLY {
        return Ok(Route::MakeTopmost);
    }
    if flags == SWP_HIDE {
        return Ok(Route::Hide);
    }
    if let Some(owner) = seen.owner && matches!(seen.shown, Shown::Visible) && after == HWND_TOP && flags == FORM_FRONT {
        return Ok(Route::RaiseForm { owner });
    }
    if after != HWND_NOTOPMOST {
        return Err(User32Case::OtherZOrder);
    }
    notopmost(flags, seen)
}
