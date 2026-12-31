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

use crate::dialog::state::Mode;
use crate::cases::User32Case;
use crate::dialog::end::Act;
use crate::dialog::keyboard::{DM_GETDEFID, Input, Keyboard, WM_GETDLGCODE, dispatch, refused};
use crate::dialog::navigate::{pressed, typed};
use crate::dialog::walk;
use sake_winapi::step::Halt;
use crate::dialog::show::Stage;
use crate::dialog::state::Modal;
use crate::message::Msg;
use crate::dialog::calls::child_by_id;

/// WM_ENABLE。
const WM_ENABLE: u32 = 0x000A;
/// WM_CANCELMODE。
const WM_CANCELMODE: u32 = 0x001F;
/// WM_QUIT。
const WM_QUIT: u32 = 0x0012;
/// WM_KEYFIRST から WM_KEYLAST まで。
const KEYS: core::ops::RangeInclusive<u32> = 0x0100..=0x0109;
/// WM_LBUTTONDOWN。
const WM_LBUTTONDOWN: u32 = 0x0201;
/// WM_ENTERIDLE (wParam は MSGF_DIALOGBOX の 0、lParam はダイアログ)。
pub const WM_ENTERIDLE: u32 = 0x0121;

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

/// 輪が取り出したメッセージの扱い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// メッセージボックスのキー。
    Box,
    /// 他のダイアログのキー。[`keys`] で扱う。
    Keys,
    /// 子の上の左ボタン。[`press`] の後で子へ渡す。
    Press,
    /// 宛先の手続きへ送る。
    Dispatch,
}

/// 取り出したメッセージの宛先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Where {
    /// ダイアログがメッセージボックスか。
    pub boxed: bool,
    /// 宛先の一番上がこのダイアログか。
    pub inside: bool,
}

/// ダイアログの輪の取り出した `message` の扱い方。
///
/// # Errors
///
/// WM_QUIT。
///
/// # 契約
/// - 後: メッセージボックスのキーは `Box`、他のダイアログのキーは `Keys`、ダイアログの中の左ボタンは `Press`、他は `Dispatch` @test(dialog::modal::tests::keys_are_routed_by_the_kind_of_dialog) @test(sake::guests dxmenu::the_default_host_matches_windows)
pub const fn route(message: &Msg, Where { boxed, inside }: Where) -> Result<Route, User32Case> {
    if message.message == WM_QUIT {
        return Err(User32Case::ModalQuit);
    }
    if message.message >= *KEYS.start() && message.message <= *KEYS.end() {
        return Ok(if boxed { Route::Box } else { Route::Keys });
    }
    Ok(if message.message == WM_LBUTTONDOWN && inside { Route::Press } else { Route::Dispatch })
}

/// ダイアログ `dialog` の輪が取り出したキーのメッセージの段。Windows の輪は IsDialogMessage と同じに扱う (guest/dlgkeys.golden)。
/// 手続きへ配るだけのものは `None`。
///
/// # Errors
///
/// 測っていないキーと、[`crate::dialog::navigate`] の拒むもの。
///
/// # 契約
/// - 後: ダイアログの外への宛先は TranslateMessage して配る段、押したキーと文字は IsDialogMessage の段、他は `None` @test(dialog::modal::tests::keys_are_asked_with_a_copy_of_the_message) @test(sake::guests dlgkeys::the_default_host_matches_windows)
pub fn keys(state: &dyn Keyboard, dialog: Hwnd, message: Msg) -> Result<Option<Vec<Act>>, Halt> {
    let target = Hwnd(message.hwnd);
    if target != dialog && !state.windows().descendants(dialog).contains(&target) {
        return Ok(Some(vec![Act::Translate(message), dispatch(message)?]));
    }
    let input = Input { dialog, message, msg: None };
    match walk::route(message.message) {
        walk::Route::Unmeasured => Err(refused(User32Case::DialogInputMessage)),
        walk::Route::Key => pressed(state, input).map(Some),
        walk::Route::Char => typed(state, input).map(Some),
        walk::Route::Click | walk::Route::Dispatch => Ok(None),
    }
}

/// 輪の取り出すメッセージが無いときに、持ち主へ WM_ENTERIDLE を送る相手と段。送り済みか、持ち主が無ければ `None`。
///
/// # 契約
/// - 後: プロパティシートでない、持ち主があって送っていないダイアログは、持ち主へ WM_ENTERIDLE (0、ダイアログ) @test(dialog::modal::tests::the_owner_hears_of_idleness_once) @test(sake::guests dlgfront::the_default_host_matches_windows)
#[must_use]
pub const fn idle(modal: &Modal, hwnd: Hwnd) -> Option<Act> {
    if matches!(modal.mode, Mode::Sheet) {
        return None;
    }
    match (modal.owner, modal.idle_told) {
        (Some(owner), false) => Some(send(owner, WM_ENTERIDLE, 0, hwnd.0)),
        (Some(_) | None, true) | (None, false) => None,
    }
}
