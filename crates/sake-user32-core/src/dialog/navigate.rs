//! IsDialogMessage と DM_SETDEFID の、送ったメッセージの答えで決まる続き。
//!
//! Windows 実機 (guest/dlgspy.golden・guest/ctlinput.golden)。符号は WM_GETDLGCODE の答え:
//! - 左のボタン: フォーカスのあるコントロールから押したコントロールへ既定の押しボタンを移してから配る。
//! - キー: フォーカスのコントロールへ、キーと MSG を渡して符号を聞く。Enter は、フォーカスが既定の押しボタンならその WM_COMMAND を、
//!   他は DM_GETDEFID の番号 (無ければ IDOK) の WM_COMMAND を送る。Esc は IDCANCEL の WM_COMMAND を送る。Tab は次の (Shift なら前の)
//!   WS_TABSTOP のコントロールへ、右と下は組の次へ、左と上は組の前へ、フォーカスと既定の押しボタンを移す。矢印では移す先へも
//!   キーと MSG を渡して符号を聞き、移す先が押しボタンなら、移す間だけ BM_SETDONTCLICK を立てる。他のキーは TranslateMessage と配ることをする。
//! - 既定の押しボタンの移し方: 移す先の符号を聞く。元と同じなら、既定でない押しボタンのときだけ DM_GETDEFID を送ってから
//!   BM_SETSTYLE で既定にする。違えば元の
//!   符号も聞き、どちらかが押しボタンなら、移す先から並びを一周して符号を聞き、既定のものを BM_SETSTYLE で既定でなくする。
//!   移す先が既定でない押しボタンだったなら既定にし、他は DM_GETDEFID を送る。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::Hwnd;
use sake_winapi::step::Halt;

use crate::accel::route::WM_COMMAND;
use crate::cases::User32Case;
use crate::dialog::calls::child_by_id;
use crate::dialog::command_id;
use crate::dialog::defid;
use crate::dialog::end::Act;
use crate::dialog::keyboard::{BM_SETDONTCLICK, BM_SETSTYLE, DEFAULT, DLGC_BUTTON, DLGC_DEFPUSHBUTTON, DLGC_HASSETSEL, DLGC_RADIOBUTTON, DLGC_STATIC, DLGC_UNDEFPUSHBUTTON, DLGC_WANTCHARS, DM_GETDEFID, Follow, IDCANCEL, IDOK, Input, Keyboard, PLAIN, PUSH, Shift, VK_SPACE, WM_GETDLGCODE, asked, asked_key, dispatch, refused, shift_acts, tell, word};
use crate::dialog::walk::{Key, Stop, Way, key, next_in_group, next_tab, wanted};
use crate::keys::VK_SHIFT;
use crate::message::Msg;
use crate::styles::WS_DISABLED;
use crate::window::Family;

/// ダイアログの直の子を `from` から一周して、既定の押しボタンを既定でなくする段。
fn strip_acts(state: &dyn Keyboard, dialog: Hwnd, from: Hwnd) -> Vec<Act> {
    let children = state.windows().get(&dialog).map(|window| window.children.clone()).absent_default(Absent::NotFound);
    let first = children.iter().position(|child| *child == from).absent(Absent::NotFound, 0);
    children.iter().skip(first).chain(children.iter().take(first)).flat_map(|&child| asked(child, WM_GETDLGCODE, 0, 0, Follow::Strip(child))).collect()
}

/// ダイアログ `dialog` が活性でなくなるときの段 (DefDlgProcA の WM_ACTIVATE): フォーカスのある子から一周して、既定の押しボタンを既定で
/// なくする (guest/dlgspy.golden の終わり)。
///
/// # 契約
/// - 後: スレッドのフォーカスが直の子にあれば、既定の押しボタンを既定でなくする段。他は空 @test(leaving_strips_only_when_the_focus_is_inside) @test(sake::guests dlgspy::the_default_host_matches_windows)
#[must_use]
pub fn left_acts(state: &dyn Keyboard, thread: ThreadId, dialog: Hwnd) -> Vec<Act> {
    match state.focus(thread) {
        Some(focus) if state.windows().get(&focus).is_some_and(|window| matches!(window.family, Family::Child { parent, .. } if parent == dialog)) => strip_acts(state, dialog, focus),
        Some(_) | None => Vec::new(),
    }
}

/// ダイアログ `dialog` の直の子と、その中の `focus` の位置。
fn stops(state: &dyn Keyboard, dialog: Hwnd, focus: Hwnd) -> Result<(Vec<Hwnd>, Vec<Stop>, usize), Halt> {
    let windows = state.windows();
    let children = windows.get(&dialog).ok_or(Halt::Broken(Broken::State("ダイアログが無い")))?.children.clone();
    let at = children.iter().position(|child| *child == focus).ok_or(Halt::Broken(Broken::State("ダイアログの子でないフォーカス")))?;
    let stops = children.iter().filter_map(|child| windows.get(child)).map(|window| Stop { style: window.style, open: window.visible() && window.style & WS_DISABLED == 0 }).collect();
    Ok((children, stops, at))
}

/// 番号 `id` の WM_COMMAND を送る段 (その番号の子があれば lParam に入れる)。
fn command(state: &dyn Keyboard, dialog: Hwnd, id: u32) -> Result<Vec<Act>, Halt> {
    let windows = state.windows();
    let child = child_by_id(windows, dialog, id);
    if child.and_then(|child| windows.get(&child)).is_some_and(|window| window.style & WS_DISABLED != 0) {
        return Err(refused(User32Case::DisabledDialogCommand));
    }
    Ok(vec![tell(dialog, WM_COMMAND, id, child.map(|child| child.0).absent(Absent::NotFound, 0))])
}

/// DM_GETDEFID の答え `answer` の番号。下の語が番号で上の語が DC_HASDEFID。答えが 0 なら既定の番号が無い。
fn default_id(answer: u32) -> Result<Option<u32>, Halt> {
    match (answer >> 16, answer) {
        (DC_HASDEFID, _) => Ok(Some(answer & 0xFFFF)),
        (_, 0) => Ok(None),
        _ => Err(refused(User32Case::DialogDefaultId)),
    }
}

/// DM_GETDEFID の答えの上の語 (既定の番号がある)。
const DC_HASDEFID: u32 = 0x534B;

/// フォーカスを移す先の符号 `code` が、中の文字を選ばないものか。
fn selectable(code: u32) -> Result<(), Halt> {
    if code & DLGC_HASSETSEL != 0 { Err(refused(User32Case::DialogFocusSelectsText)) } else { Ok(()) }
}

/// フォーカスのコントロールの符号 `code` を受けて、押したキーを扱う。
fn pressed_with(state: &dyn Keyboard, thread: ThreadId, input: Input, code: u32) -> Result<Vec<Act>, Halt> {
    let Input { dialog, message, .. } = input;
    let focus = Hwnd(message.hwnd);
    let kind = key(word(message.wparam)?);
    if wanted(code, kind) || kind == Key::Other {
        return Ok(vec![Act::Translate(message), dispatch(message)?]);
    }
    match kind {
        Key::Other => Ok(Vec::new()),
        Key::Enter => Ok(asked(focus, WM_GETDLGCODE, 0, 0, Follow::Entered(input)).to_vec()),
        Key::Escape => command(state, dialog, IDCANCEL),
        Key::Tab => {
            let way = if state.down(thread, VK_SHIFT) { Way::Previous } else { Way::Next };
            let (children, stops, at) = stops(state, dialog, focus)?;
            let to = children.get(next_tab(&stops, at, way)).copied().absent(Absent::NotFound, focus);
            Ok(asked(to, WM_GETDLGCODE, 0, 0, Follow::Tabbed(Shift { dialog, from: focus, to })).to_vec())
        }
        Key::Arrow(way) => {
            let (children, stops, at) = stops(state, dialog, focus)?;
            let to = children.get(next_in_group(&stops, at, way)).copied().absent(Absent::NotFound, focus);
            if to == focus {
                return Ok(Vec::new());
            }
            Ok(asked_key(to, input, Follow::Arrowed(Shift { dialog, from: focus, to }))?.to_vec())
        }
    }
}

/// 前の段の答え `answer` を見て、続きの段を決める。
///
/// # 契約
/// - 拒む: DM_GETDEFID の 0 でない答え、EM_SETSEL の要る移す先、ラジオボタンへの矢印、使えない番号の WM_COMMAND、32 ビットに収まらない引数
/// - 後: モジュールの説明の順の、次の段 @test(a_default_id_answer_is_refused) @test(sake::guests dlgspy::the_default_host_matches_windows) @test(sake::guests ctlinput::the_default_host_matches_windows)
///
/// # Errors
///
/// 契約の拒むもの。
pub fn act(state: &mut dyn Keyboard, thread: ThreadId, follow: Follow, answer: u32) -> Result<Vec<Act>, Halt> {
    match follow {
        Follow::Pressed(input) => pressed_with(state, thread, input, answer),
        Follow::Lettered(input) => {
            if answer & DLGC_WANTCHARS == 0 {
                return Err(refused(User32Case::DialogInputMessage));
            }
            Ok(vec![dispatch(input.message)?])
        }
        Follow::Entered(input) => {
            let focus = Hwnd(input.message.hwnd);
            if answer & DLGC_DEFPUSHBUTTON != 0 {
                let Some(Family::Child { id, .. }) = state.windows().get(&focus).map(|window| window.family) else { return Ok(Vec::new()) };
                return Ok(vec![tell(input.dialog, WM_COMMAND, command_id(id), focus.0)]);
            }
            Ok(asked(input.dialog, DM_GETDEFID, 0, 0, Follow::Chosen(input.dialog)).to_vec())
        }
        Follow::Chosen(dialog) => {
            match default_id(answer)? {
                Some(id) => command(state, dialog, id),
                None => command(state, dialog, IDOK),
            }
        }
        Follow::Tabbed(shift) => {
            selectable(answer)?;
            let [code, to] = shift_acts(shift);
            Ok(vec![Act::Focus(shift.to), code, to])
        }
        Follow::Arrowed(shift) => {
            if answer & DLGC_RADIOBUTTON != 0 {
                return Err(refused(User32Case::DialogArrowToRadio));
            }
            if answer & DLGC_STATIC != 0 {
                return Ok(Vec::new());
            }
            let quiet = answer & PUSH != 0;
            let mut acts = if quiet { vec![tell(shift.to, BM_SETDONTCLICK, 1, 0)] } else { Vec::new() };
            acts.extend(asked(shift.to, WM_GETDLGCODE, 0, 0, Follow::Entering { shift, quiet }));
            Ok(acts)
        }
        Follow::Entering { shift, quiet } => {
            selectable(answer)?;
            let mut acts = vec![Act::Focus(shift.to)];
            if quiet {
                acts.push(tell(shift.to, BM_SETDONTCLICK, 0, 0));
            }
            acts.extend(shift_acts(shift));
            Ok(acts)
        }
        Follow::To(shift) => {
            if shift.from == shift.to {
                if answer & DLGC_UNDEFPUSHBUTTON == 0 {
                    return Ok(Vec::new());
                }
                let [get, settled] = asked(shift.dialog, DM_GETDEFID, 0, 0, Follow::Settled);
                return Ok(vec![get, settled, tell(shift.to, BM_SETSTYLE, DEFAULT, 1)]);
            }
            Ok(asked(shift.from, WM_GETDLGCODE, 0, 0, Follow::From { shift, code: answer }).to_vec())
        }
        Follow::From { shift, code } => {
            let mut acts = if (answer | code) & PUSH != 0 { strip_acts(state, shift.dialog, shift.to) } else { Vec::new() };
            if code & DLGC_UNDEFPUSHBUTTON != 0 {
                acts.push(tell(shift.to, BM_SETSTYLE, DEFAULT, 1));
            } else {
                acts.extend(asked(shift.dialog, DM_GETDEFID, 0, 0, Follow::Former(shift.dialog)));
            }
            Ok(acts)
        }
        Follow::Strip(child) => Ok(if answer & DLGC_DEFPUSHBUTTON != 0 { vec![tell(child, BM_SETSTYLE, PLAIN, 1)] } else { Vec::new() }),
        Follow::Retarget { dialog, to, id } => defid::moved(state, dialog, id, Some((to, answer))),
        Follow::Walk { target, old } => defid::walked(state, target, Some((old, answer))),
        Follow::Restore(old) => Ok(defid::restored(old, answer)),
        Follow::Typed => {
            if answer & DLGC_BUTTON == 0 || answer & DLGC_WANTCHARS != 0 {
                return Err(refused(User32Case::DialogInputMessage));
            }
            Ok(Vec::new())
        }
        Follow::Former(dialog) => {
            let Some(button) = default_id(answer)?.and_then(|id| child_by_id(state.windows(), dialog, id)) else { return Ok(Vec::new()) };
            Ok(asked(button, WM_GETDLGCODE, 0, 0, Follow::Regain(button)).to_vec())
        }
        Follow::Regain(button) => Ok(if answer & DLGC_UNDEFPUSHBUTTON != 0 { vec![tell(button, BM_SETSTYLE, DEFAULT, 1)] } else { Vec::new() }),
        Follow::Settled => {
            if answer != 0 {
                return Err(refused(User32Case::DialogDefaultId));
            }
            Ok(Vec::new())
        }
    }
}

/// 左のボタンを押したメッセージの段。
///
/// # Errors
///
/// スレッドにフォーカスが無いか、32 ビットに収まらない引数。
pub(crate) fn clicked(state: &dyn Keyboard, thread: ThreadId, dialog: Hwnd, message: Msg) -> Result<Vec<Act>, Halt> {
    let from = state.focus(thread).ok_or(refused(User32Case::DialogWithoutFocus))?;
    let mut acts = shift_acts(Shift { dialog, from, to: Hwnd(message.hwnd) }).to_vec();
    acts.push(dispatch(message)?);
    Ok(acts)
}

/// キーを押したメッセージの段。
///
/// # Errors
///
/// 宛先がダイアログの直の子でないか、32 ビットに収まらない引数。
pub(crate) fn pressed(state: &dyn Keyboard, input: Input) -> Result<Vec<Act>, Halt> {
    let focus = Hwnd(input.message.hwnd);
    if state.windows().get(&focus).is_none_or(|window| !matches!(window.family, Family::Child { parent, .. } if parent == input.dialog)) {
        return Err(refused(User32Case::DialogKeyOutsideControl));
    }
    Ok(asked_key(focus, input, Follow::Pressed(input))?.to_vec())
}

/// 文字のメッセージの段。
///
/// # Errors
///
/// 一行の Edit でない宛先への、スペースでない文字。
pub(crate) fn typed(state: &dyn Keyboard, input: Input) -> Result<Vec<Act>, Halt> {
    let target = Hwnd(input.message.hwnd);
    let follow = if state.plain_edit(target) {
        Follow::Lettered(input)
    } else if input.message.wparam == VK_SPACE {
        Follow::Typed
    } else {
        return Err(refused(User32Case::DialogInputMessage));
    };
    Ok(asked_key(target, input, follow)?.to_vec())
}
