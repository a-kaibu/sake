//! モーダルのダイアログの持ち主の止め方と、輪の中の左ボタンの段。
//!
//! Windows 実機 (guest/dlgowner.golden) で測った: 作る前に持ち主へ WM_CANCELMODE、WS_DISABLED を付けて WM_ENABLE (0) を送り、
//! EndDialog が WS_DISABLED を外して WM_ENABLE (1) を送る。guest/dxmenu.golden: 子の上で左ボタンを押すと、子が押しボタンなら既定を
//! その子へ移し、他ならダイアログへ DM_GETDEFID を送る。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};
use sake_winapi::args::Hwnd;
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::dialog::end::Act;
use crate::dialog::keyboard::{DM_GETDEFID, WM_GETDLGCODE};
use crate::dialog::show::Stage;
use crate::dialog::calls::child_by_id;

/// WM_ENABLE。
const WM_ENABLE: u32 = 0x000A;
/// WM_CANCELMODE。
const WM_CANCELMODE: u32 = 0x001F;

/// 値の引数のメッセージを送る段。
const fn send(hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Act {
    Act::Send { hwnd, message, wparam, lparam }
}

/// 持ち主 `owner` を止める段。`unfocus` なら、持ち主かその子にあるフォーカスを止める前に外す (guest/dlgfront.golden)。
///
/// # 契約
/// - 後: WM_CANCELMODE → (フォーカスを外す) → WS_DISABLED → WM_ENABLE (0) @test(dialog::modal::tests::the_owner_is_stopped_before_it_loses_the_focus)
#[must_use]
pub fn disable(owner: Hwnd, unfocus: bool) -> Vec<Act> {
    let mut acts = vec![send(owner, WM_CANCELMODE, 0, 0)];
    acts.extend(unfocus.then_some(Act::Unfocus));
    acts.extend([Act::Disable(owner), send(owner, WM_ENABLE, FALSE, 0)]);
    acts
}

/// 開くときに止めた持ち主 `owner` を動かす段 (EndDialog)。
///
/// # 契約
/// - 後: 持ち主があれば WS_DISABLED を外して WM_ENABLE (1) を送る段、無ければ空 @test(dialog::modal::tests::enabling_undoes_the_stop)
#[must_use]
pub fn enable(owner: Option<Hwnd>) -> Vec<Act> {
    owner.into_iter().flat_map(|owner| [Act::Undisable(owner), send(owner, WM_ENABLE, TRUE, 0)]).collect()
}

/// `children` に、見えるゲストのクラスの子があるか。
fn shows_guest_class(stage: &dyn Stage, children: &[Hwnd]) -> bool {
    for &child in children {
        if stage.windows().get(&child).is_some_and(crate::window::Window::visible) && stage.guest_class(child) {
            return true;
        }
    }
    false
}

/// ダイアログ `hwnd` の中の `target` の上で左ボタンを押した、子へ渡す前の段。
///
/// # Errors
///
/// ダイアログそのもの、DM_GETDEFID のボタンが既定でない間の、押しボタンでない子。
///
/// # 契約
/// - 後: 押しボタンなら他の押しボタンの既定を外して `target` を既定にする段、他の子なら DM_GETDEFID @test(dialog::modal::tests::a_press_on_a_button_moves_the_default) @test(sake::guests dxmenu::the_default_host_matches_windows)
pub fn press(stage: &dyn Stage, hwnd: Hwnd, target: Hwnd) -> Result<Vec<Act>, User32Case> {
    if target == hwnd {
        return Err(User32Case::DialogBackgroundPress);
    }
    let windows = stage.windows();
    let default_of = |button: Hwnd| stage.push_default(button);
    let become_default = |button: Hwnd, value: bool| [Act::Default { hwnd: button, default: value }, Act::Invalidate(button)];
    let mut acts = Vec::new();
    let children = windows.get(&hwnd).map(|window| window.children.as_slice()).absent(Absent::NotFound, &[]);
    if let Some(already) = default_of(target) {
        for child in windows.descendants(hwnd) {
            if child != target && default_of(child) == Some(true) {
                acts.extend(become_default(child, false));
            }
        }
        // 押しボタンの既定を外して回るとき、子ごとに WM_GETDLGCODE を送る (コントロールの手続きの答えは同じなので、ゲストの子だけに見える)。
        for &child in children {
            if stage.guest(child) {
                acts.push(send(child, WM_GETDLGCODE, 0, 0));
            }
        }
        // 既に既定のボタンは、外してから DM_GETDEFID の答えの既定として付け直す。
        if already {
            acts.push(send(hwnd, DM_GETDEFID, 0, 0));
        }
        acts.extend(become_default(target, true));
    } else if shows_guest_class(stage, children) {
        return Err(User32Case::PushButtonDefaultChange);
    } else {
        let id = stage.modal(hwnd).map(|modal| modal.def_id);
        if id.and_then(|id| child_by_id(windows, hwnd, id)).and_then(default_of) == Some(false) {
            return Err(User32Case::PushButtonDefaultChange);
        }
        acts.push(send(hwnd, DM_GETDEFID, 0, 0));
    }
    Ok(acts)
}
