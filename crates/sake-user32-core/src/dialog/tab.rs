//! ダイアログの項目の並び: GetDlgItem・GetNextDlgTabItem。並びと起点からの決まりは [`crate::tabbing`]。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Bool32, Hwnd, Number};
use sake_winapi::step::{Answer, Halt};

use crate::cases::User32Case;
use crate::dialog::calls::Items;
use crate::dialog::walk::Way;
use crate::tabbing::{self, Found, Start};
use crate::template::Styles;
use crate::windows::Windows;

/// WS_EX_CONTROLPARENT。
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;

/// 隠れた WS_EX_CONTROLPARENT の子の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hidden {
    /// 中を並べず、自身を並べる (Tab キーの移り先)。
    Leaf,
    /// 中を代わりに並べる (既定の押しボタンを探す一周。隠れたプロパティシートのページの中のボタンも問う。guest/sheettabs.golden)。
    Descend,
}

/// ダイアログ `dialog` の並び (並びの順の子) と、それぞれが止まるものか。中を並べる親は、その子を代わりに並べる。
///
/// # 契約
/// - 拒む: 使えない WS_EX_CONTROLPARENT の子があれば [`User32Case::DialogDisabledParent`]
/// - 後: 子の並びを深さ優先でたどった並び @test(a_tree_of_plain_children_lists_itself) @test(sake::guests dlgnext::the_default_host_matches_windows)
pub fn collected(windows: &Windows, dialog: Hwnd, hidden: Hidden) -> Result<(Vec<Hwnd>, Vec<bool>), User32Case> {
    let children = |hwnd: Hwnd| match windows.get(&hwnd) {
        Some(window) => window.children.iter().rev().copied().collect::<Vec<_>>(),
        None => Vec::new(),
    };
    let (mut found, mut stops) = (Vec::new(), Vec::new());
    let mut rest = children(dialog);
    while let Some(child) = rest.pop() {
        let Some(window) = windows.get(&child) else { continue };
        match tabbing::node(Styles { style: window.style, ex_style: window.ex_style }) {
            tabbing::Node::Parent => rest.extend(children(child)),
            tabbing::Node::Leaf { .. } if hidden == Hidden::Descend && !window.visible() && window.ex_style & WS_EX_CONTROLPARENT != 0 => {
                rest.extend(children(child));
            }
            tabbing::Node::Leaf { stop } => {
                found.push(child);
                stops.push(stop);
            }
            tabbing::Node::DisabledParent => return Err(User32Case::DialogDisabledParent),
        }
    }
    Ok((found, stops))
}

/// `hwnd` が `ancestor` の子孫か。
///
/// # 契約
/// - 後: 親をたどって `ancestor` に着けば真 (自分自身は偽) @test(a_tree_of_plain_children_lists_itself)
#[must_use]
pub fn under(windows: &Windows, hwnd: Hwnd, ancestor: Hwnd) -> bool {
    let mut at = hwnd;
    while let Some(parent) = windows.parent_of(at) {
        if parent == ancestor {
            return true;
        }
        at = parent;
    }
    false
}

/// `GetDlgItem(hwnd, id)`。
///
/// # 契約
/// - 後: 番号 `id` の子。無ければ ERROR_CONTROL_ID_NOT_FOUND、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(sake::guests dialog::the_default_host_matches_windows)
pub fn get_dlg_item(state: Items<'_>, (hwnd, id): (Hwnd, Number)) -> Result<Answer, Halt> {
    Ok(match state.item_of_any_thread(hwnd, id, 0)? {
        Ok(child) => Answer::new(child.0),
        Err(answer) => answer,
    })
}

/// `GetNextDlgTabItem(dialog, control, previous)`。
///
/// # 契約
/// - 拒む: 使えない WS_EX_CONTROLPARENT の子、並びに無い起点で WS_TABSTOP の無いダイアログ
/// - 後: 次か前の WS_TABSTOP のコントロール (最後のエラーは変えない)。ダイアログの子孫でない起点は NULL。無いウィンドウは
///   ERROR_INVALID_WINDOW_HANDLE で NULL @test(sake::guests dlgnext::the_default_host_matches_windows)
pub fn get_next_dlg_tab_item(state: Items<'_>, (dialog, control, previous): (Hwnd, Hwnd, Bool32)) -> Result<Answer, Halt> {
    if !state.windows.contains_key(&dialog) {
        return state.missing(dialog, 0);
    }
    if control.0 != 0 && !state.windows.contains_key(&control) {
        return state.missing(control, 0);
    }
    if control.0 != 0 && control != dialog && !under(state.windows, control, dialog) {
        return Ok(Answer::new(0));
    }
    let (found, stops) = collected(state.windows, dialog, Hidden::Leaf).map_err(|case| Halt::Refused(case.into()))?;
    let start = if control.0 == 0 || control == dialog {
        Start::Dialog
    } else {
        match found.iter().position(|one| *one == control) {
            Some(at) => Start::Listed(at),
            None => Start::Unlisted,
        }
    };
    let way = if previous.0 == 0 { Way::Next } else { Way::Previous };
    let Some(answered) = tabbing::walk(&stops, start, way) else { return Err(Halt::Refused(User32Case::DialogNoTabStop.into())) };
    Ok(Answer::new(match answered {
        Found::Nothing => 0,
        Found::Start => control.0,
        // 並びの位置は `walk` が並びの中で返す。
        Found::At(at) => match found.get(at) {
            Some(one) => one.0,
            None => return Err(Halt::Refused(User32Case::DialogNoTabStop.into())),
        },
    }))
}

/// `GetDialogBaseUnits()`: 系の書体の基準の単位 (縦 16、横 8。Windows 実機 guest/dialog.golden の base.units)。
///
/// # 契約
/// - 後: 0x00100008 @test(sake::guests dialog::the_default_host_matches_windows)
pub const fn get_dialog_base_units(_: Items<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(SYSTEM_BASE_UNITS))
}

/// 系の書体の基準の単位。
pub const SYSTEM_BASE_UNITS: u32 = 0x0010_0008;
