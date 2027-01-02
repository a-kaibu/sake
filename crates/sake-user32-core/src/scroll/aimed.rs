//! SetScrollRange・SetScrollPos・ShowScrollBar の相手のウィンドウの判断。

#[cfg(test)]
mod tests;

use super::How;
use sake_winapi::args::Hwnd;

use super::{LastError, Settled, WS_HSCROLL, WS_VSCROLL};
use crate::childframe::captioned_child;
use crate::restyle::WS_CHILD;
use crate::styles::{WS_CAPTION, without_bars};
use crate::template::Styles;
use crate::window::{Family, Window};
use crate::windows::Windows;
use crate::winframe::modal_window;

/// 見える印のあるウィンドウを受けるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// 受けない。
    Refused,
    /// 隠れた親の中の、題名の欄と大きさの枠のある子 (guest/childscroll.golden) と、見える棒のある子 (guest/paneshown.golden) は受ける。
    Child,
}

/// ウィンドウ `window` が、範囲を置く形を測っていない相手か。`open` は、見える棒のある開いた子の枠
/// ([`crate::childframe::open_frame`]) を受ける呼び方でその形の時に真。
///
/// # 契約
/// - 後: 題名の欄の無いトップレベルか、`seen` の受けない見えるウィンドウか、モーダルの枠なら真 @test(a_top_window_without_a_caption_is_another_window) @test(sake::guests scrollbar::the_default_host_matches_windows) @test(sake::guests childscroll::the_default_host_matches_windows)
#[must_use]
pub fn other_window(windows: &Windows, window: &Window, seen: Seen, open: bool) -> bool {
    let captioned = window.style & WS_CAPTION == WS_CAPTION;
    let child = window.style & WS_CHILD != 0;
    let hidden_by_parent = seen == Seen::Child
        && captioned_child(Styles { style: window.style, ex_style: window.ex_style })
        && matches!(window.family, Family::Child { parent, .. } if !windows.shown(parent));
    let shown = window.visible() && !open && !hidden_by_parent;
    !captioned && !child || shown || modal_window(Styles { style: without_bars(window.style), ex_style: window.ex_style })
}

/// 子のウィンドウの `how` の呼び出しの置いた結果: 題名の欄は描き直さない。
///
/// 題名の欄のある子は最後のエラーを 0 にし、見える棒のある子 (`barred`) は最後のエラーを変えない。子でなければ変えない。見える子の最後のバーを消した呼び出しは、SetScrollRange なら
/// ERROR_NO_SCROLLBARS (guest/paneadd.golden)、SetScrollInfo なら 0 (guest/childinfo.golden)。
///
/// # 契約
/// - 後: 子は描き直し無し、題名の欄のある子は最後のエラーも 0 @test(a_child_is_never_redrawn_and_others_are_unchanged) @test(sake::guests childframe::the_default_host_matches_windows) @test(sake::guests childscroll::the_default_host_matches_windows)
#[must_use]
pub fn for_child(window: &Window, settled: Settled, barred: bool, how: How) -> Settled {
    if window.style & WS_CHILD == 0 {
        return settled;
    }
    let error = if captioned_child(Styles { style: window.style, ex_style: window.ex_style }) {
        Some(LastError::Success)
    } else if barred && settled.style & (WS_HSCROLL | WS_VSCROLL) == 0 {
        Some(match how {
            How::Child | How::Info => LastError::Success,
            How::Range | How::Position => LastError::NoScrollBars,
        })
    } else {
        settled.error.filter(|_| !barred)
    };
    Settled { draws: 0, error, ..settled }
}

/// [`for_child`] を、ハンドルで引く形。無いウィンドウは変えない。
///
/// # 契約
/// - 後: 上の通り @test(a_child_is_never_redrawn_and_others_are_unchanged)
#[must_use]
pub fn for_handle(windows: &Windows, hwnd: Hwnd, settled: Settled, barred: bool, how: How) -> Settled {
    let Some(window) = windows.get(&hwnd) else { return settled };
    for_child(window, settled, barred, how)
}
