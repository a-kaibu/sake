//! DefDlgProc の DM_SETDEFID (Windows 実機 guest/dlgdefid.golden)。
//!
//! 既定の番号は、子のダイアログ (DS_CONTROL) へ送っても、一番外のダイアログのものを読み書きする。DM_SETDEFID は、送り先の直の子の
//! うち番号のもの (移す先) に符号を聞き、番号が今と違えば、今の番号のコントロール (元) に符号を聞き、どちらかが押しボタンなら
//! 一番外のダイアログの並びを移す先 (無ければ初め) から一周して既定の押しボタンを既定でなくし、移す先が押しボタンなら既定にする。そうでなければ元に
//! もう一度符号を聞き、既定でない押しボタンなら既定に戻す。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_core::end::Broken;
use sake_winapi::step::Halt;

use crate::dialog::end::Act;
use crate::dialog::keyboard::{BM_SETSTYLE, DEFAULT, DLGC_UNDEFPUSHBUTTON, DM_GETDEFID, Follow, Keyboard, PUSH, WM_GETDLGCODE, asked, refused, tell};
use crate::dialog::state::Dialogs;
use crate::dialog::tab::{self, Hidden};
use crate::dialog::calls::child_by_id;
use crate::window::Family;
use crate::windows::Windows;

/// DM_SETDEFID の移す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Target {
    /// 一番外のダイアログ。
    outer: Hwnd,
    /// 移す先のコントロール。
    to: Option<Hwnd>,
    /// 移す先が押しボタンか。
    push: bool,
}

/// `dialog` を中に持つ一番外のダイアログ (子のダイアログでなければ自身)。
///
/// # 契約
/// - 後: 親がダイアログである限り上へたどった先 @test(the_outermost_dialog_is_found)
#[must_use]
pub fn root(windows: &Windows, dialogs: &(impl Dialogs + ?Sized), dialog: Hwnd) -> Hwnd {
    let mut at = dialog;
    loop {
        let Some(Family::Child { parent, .. }) = windows.get(&at).map(|window| window.family) else { return at };
        if dialogs.modal(parent).is_none() {
            return at;
        }
        at = parent;
    }
}

/// DM_SETDEFID を始める段。
///
/// # 契約
/// - 拒む: 使えない WS_EX_CONTROLPARENT の子のあるダイアログ
/// - 後: 番号の直の子があれば符号を聞き、無ければ [`moved`] の段 @test(a_numbered_child_is_asked_first) @test(sake::guests dlgdefid::the_default_host_matches_windows)
///
/// # Errors
///
/// 契約の拒むもの。
pub fn set(state: &mut dyn Keyboard, dialog: Hwnd, id: u32) -> Result<Vec<Act>, Halt> {
    match child_by_id(state.windows(), dialog, id) {
        Some(to) => Ok(asked(to, WM_GETDLGCODE, 0, 0, Follow::Retarget { dialog, to, id }).to_vec()),
        None => moved(state, dialog, id, None),
    }
}

/// 一番外のダイアログの並び (`hidden` の扱いで中を並べる)。
fn listed(state: &dyn Keyboard, dialog: Hwnd, hidden: Hidden) -> Result<Vec<Hwnd>, Halt> {
    tab::collected(state.windows(), dialog, hidden).map(|(all, _)| all).map_err(refused)
}

/// 移す先 `to` (符号 `code`) が分かった後の段。
///
/// # Errors
///
/// 使えない WS_EX_CONTROLPARENT の子のあるダイアログ。
pub(crate) fn moved(state: &mut dyn Keyboard, dialog: Hwnd, id: u32, to: Option<(Hwnd, u32)>) -> Result<Vec<Act>, Halt> {
    let outer = root(state.windows(), state, dialog);
    let current = state.modal(outer).ok_or(Halt::Broken(Broken::State("ダイアログが無い")))?.def_id;
    // 番号が今と同じで移す先があれば、一周せず、既定でない押しボタンだけを一番外に番号を聞いてから既定にする
    // (guest/dlgdefid.golden の二度目の set)。移す先が無ければ、番号が同じでも元を一周して戻す。
    if let (true, Some((to, code))) = (current == id, to) {
        return Ok(if code & DLGC_UNDEFPUSHBUTTON == 0 { Vec::new() } else { vec![get_def_id(outer), tell(to, BM_SETSTYLE, DEFAULT, 1)] });
    }
    // 元は隠れた親の中を探さない (そのボタンには元の符号を聞かない。guest/sheettabs.golden の numbered)。一周は中も問う。
    let all = listed(state, outer, Hidden::Leaf)?;
    let windows = state.windows();
    let old = all.iter().copied().find(|child| current != 0 && matches!(windows.get(child).map(|window| window.family), Some(Family::Child { id, .. }) if id == current));
    let modal = state.modal_mut(outer).ok_or(Halt::Broken(Broken::State("ダイアログが無い")))?;
    (modal.def_id, modal.def_chosen) = (id, true);
    let target = Target { outer, to: to.map(|(to, _)| to), push: to.is_some_and(|(_, code)| code & PUSH != 0) };
    match old {
        Some(old) => Ok(asked(old, WM_GETDLGCODE, 0, 0, Follow::Walk { target, old }).to_vec()),
        None => walked(state, target, None),
    }
}

/// 元 (コントロールと符号) `old` が分かった後の、一周と既定を当てる段。
///
/// # Errors
///
/// 使えない WS_EX_CONTROLPARENT の子のあるダイアログ。
pub(crate) fn walked(state: &dyn Keyboard, target: Target, old: Option<(Hwnd, u32)>) -> Result<Vec<Act>, Halt> {
    let found = old.is_some();
    let old = old.filter(|(_, code)| code & PUSH != 0).map(|(old, _)| old);
    if !target.push && old.is_none() {
        return Ok(if found { vec![get_def_id(target.outer)] } else { Vec::new() });
    }
    let all = listed(state, target.outer, Hidden::Descend)?;
    let first = target.to.and_then(|to| all.iter().position(|child| *child == to)).absent(Absent::NotFound, 0);
    let mut acts: Vec<Act> = all.iter().skip(first).chain(all.iter().take(first)).flat_map(|&child| asked(child, WM_GETDLGCODE, 0, 0, Follow::Strip(child))).collect();
    match (target.to, old) {
        (Some(to), _) if target.push => acts.push(tell(to, BM_SETSTYLE, DEFAULT, 1)),
        (_, Some(old)) => {
            acts.push(get_def_id(target.outer));
            acts.extend(asked(old, WM_GETDLGCODE, 0, 0, Follow::Restore(old)));
        }
        (_, None) => {}
    }
    Ok(acts)
}

/// 一番外のダイアログ `outer` に今の番号を聞く段 (答えは使わない。手続きに届くことを実機に合わせる)。
const fn get_def_id(outer: Hwnd) -> Act {
    tell(outer, DM_GETDEFID, 0, 0)
}

/// 元 `old` の符号 `code` を受けて、既定でない押しボタンなら既定に戻す段。
pub(crate) fn restored(old: Hwnd, code: u32) -> Vec<Act> {
    if code & DLGC_UNDEFPUSHBUTTON != 0 { vec![tell(old, BM_SETSTYLE, DEFAULT, 1)] } else { Vec::new() }
}
