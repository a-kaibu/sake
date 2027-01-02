//! 子が自分の縁と棒を描くかを、ウィンドウの表と手続きの持ち主から決める。

#[cfg(test)]
mod tests;

use sake_winapi::args::Hwnd;

use super::{WS_BARS, WS_EX_CLIENTEDGE, insets};
use crate::styles::{WS_BORDER, WS_HSCROLL, WS_VISIBLE, WS_VSCROLL};
use sake_geom::Size;
use sake_raster::gdi::region::Area;
use crate::template::Styles;
use crate::window::{Family, Window};
use crate::windows::Windows;

/// 非クライアントを描くかに関わる、手続きの持ち主の違い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Painter {
    /// ゲストが登録したクラスの手続き。
    Guest,
    /// 一行の入力欄のコントロール (コンボの中でないもの)。
    LineEdit,
    /// ほかの持ち主。
    Other,
}

/// 子 `window` の枠を決める様式。隠れた親の中の子は何も描かないので、WS_VISIBLE の無い子と同じ形 (guest/scrollframe.golden)。
///
/// # 契約
/// - 後: 隠れた親の中の子なら WS_VISIBLE を外した様式、他はそのままの様式 @test(a_child_of_a_hidden_parent_loses_the_visible_bit)
#[must_use]
pub fn frame_style(windows: &Windows, window: &Window) -> u32 {
    match window.family {
        Family::Child { parent, .. } if !windows.shown(parent) => window.style & !WS_VISIBLE,
        Family::Child { .. } | Family::Owned { .. } | Family::Top => window.style,
    }
}

/// 自分の縁か棒を描く子か: 見えるゲストのクラスの子で、WS_BORDER か棒の様式を持つもの。
///
/// # 契約
/// - 後: 上の形なら真 @test(only_visible_guest_children_with_edges_draw_them)
#[must_use]
pub const fn framed_itself(window: &Window, painter: Painter) -> bool {
    matches!(window.family, Family::Child { .. }) && matches!(painter, Painter::Guest) && window.visible() && window.style & (WS_BORDER | WS_BARS) != 0
}

/// 見える、スクロールバーの様式を持つ子か。
///
/// # 契約
/// - 後: 上の形なら真 @test(only_visible_children_with_bar_styles_are_barred_windows)
#[must_use]
pub const fn barred_window(window: &Window) -> bool {
    matches!(window.family, Family::Child { .. }) && window.visible() && window.style & WS_BARS != 0
}

/// 描いていないスクロールバーのある大きさ `client` の子の、更新の領域を囲む長方形: バーの帯と合わせた長方形をクライアントで切る
/// (Windows 実機 guest/listscroll.golden の nine)。
///
/// # 契約
/// - 後: 縦のバーがあれば上端から下端まで右端まで、横のバーがあれば左端から右端まで下端まで広げる @test(bar_strips_widen_the_update_bounds)
#[must_use]
pub fn with_bars(bounds: Area, style: u32, client: Size<u32>) -> Area {
    let (right, bottom) = (i64::from(client.width), i64::from(client.height));
    let mut area = bounds;
    if style & WS_VSCROLL != 0 {
        area = Area { top: 0, right, bottom, ..area };
    }
    if style & WS_HSCROLL != 0 {
        area = Area { left: 0, right, bottom, ..area };
    }
    area
}

/// 見える、縁 (WS_EX_CLIENTEDGE) のある一行の入力欄か。
///
/// # 契約
/// - 後: 上の形なら真 @test(only_visible_edged_line_edits_are_edged_fields)
#[must_use]
pub const fn edged_field(window: &Window, painter: Painter) -> bool {
    matches!(painter, Painter::LineEdit) && window.ex_style == WS_EX_CLIENTEDGE && window.visible()
}

/// 見える、縁と棒を自分で描く子 ([`framed_itself`]) で、親が見え、隠れていれば [`insets`] の測った形か。
///
/// # 契約
/// - 後: 上の形なら真 @test(an_open_frame_is_framed_and_inside_shown_parents)
#[must_use]
pub fn open_frame(windows: &Windows, hwnd: Hwnd, painter: Painter) -> bool {
    windows.get(&hwnd).is_some_and(|window| {
        framed_itself(window, painter) && frame_style(windows, window) == window.style && insets(Styles { style: window.style & !WS_VISIBLE, ex_style: window.ex_style }).is_ok()
    })
}

/// 見える棒のある [`open_frame`] の子か。
///
/// # 契約
/// - 後: 上の形なら真 @test(an_open_frame_is_framed_and_inside_shown_parents)
#[must_use]
pub fn barred(windows: &Windows, hwnd: Hwnd, painter: Painter) -> bool {
    open_frame(windows, hwnd, painter) && windows.get(&hwnd).is_some_and(|window| window.style & WS_BARS != 0)
}
