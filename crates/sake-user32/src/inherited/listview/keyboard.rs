//! キーと打った文字 ([`super`])。

use crate::User;
use crate::cases::User32Case;
use crate::seq;
use crate::seq::Check;
use crate::seq::Step;
use sake::end::End;
use sake::host::Vk;
use sake::win::Reply;
use sake::win::api::TRUE;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::listview::Change;
use sake_user32_core::listview::keys;
use sake_user32_core::listview::keys::Follow;
use sake_user32_core::listview::keys::Held;
use sake_user32_core::listview::keys::Key;
use sake_user32_core::listview::keys::Listing;
use sake_user32_core::listview::keys::Pressed;
use sake_user32_core::listview::scroll::View;
use super::note::Note;
use super::{API, act::Act, state::ListView, commit, notify, state::state_of, step_of, then, view::viewed};

/// 仮想キー。
const VK_RETURN: u32 = 0x0D;

/// LVN_KEYDOWN の答えを受けた後の段。親が 0 でない値を返せば何もしない。
pub(super) fn pressed_key(list: &mut ListView, hwnd: Hwnd, (vk, held): (u32, Held), (answer, height): (u32, u32)) -> Result<Vec<Step>, End> {
    Ok(if answer != 0 {
        Vec::new()
    } else if vk == VK_RETURN && !list.rows.is_empty() {
        vec![notify(list, hwnd, Note::Return, Check::Nothing), notify(list, hwnd, Note::Activate(held), Check::Nothing)]
    } else if let Some(key) = Key::of(vk) {
        let view = viewed(list, height);
        let states = list.states();
        let pressed = keys::press(Listing { states: &states, mark: list.mark, single: list.single, view }, key, held);
        steps_of(list, hwnd, pressed)
    } else {
        Vec::new()
    })
}

/// フォーカスを外す CHANGING の答えを受けた後の段。親が拒めば移らない。
pub(super) fn unfocused(hwnd: Hwnd, change: Change, follow: Follow, answer: u32) -> Vec<Step> {
    if answer != 0 {
        return Vec::new();
    }
    let mut steps = vec![commit(hwnd, change, change)];
    for phase in keys::released(follow) {
        steps.push(step_of(hwnd, phase));
    }
    steps
}

/// 起点を覚えて、キーの手順の段を作る。
pub(super) fn steps_of(list: &mut ListView, hwnd: Hwnd, pressed: Pressed) -> Vec<Step> {
    list.mark = pressed.mark;
    let show = pressed.show.map(|item| then(hwnd, Act::Show(item)));
    pressed.phases.into_iter().map(|phase| step_of(hwnd, phase)).chain(show).collect()
}

/// 押されている Shift と Ctrl (呼び出したスレッドのキーの状態)。
pub(super) fn held(ctx: &Ctx<'_, '_, User>) -> Held {
    let thread = ctx.at().thread;
    let down = |vk| ctx.dll().queues.get(&thread).is_some_and(|queue| queue.keys.key_state(Vk(vk)) & 0x8000 != 0);
    Held { shift: down(0x10), control: down(0x11) }
}

/// WM_KEYDOWN: 親に LVN_KEYDOWN を送ってから、キーの動きをする。
pub(super) fn key_down(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, vk: u32) -> Result<Reply, End> {
    let held = held(ctx);
    let list = state_of(ctx.dll_mut(), hwnd)?;
    list.swallow = list.swallow.pressed(vk, held);
    let steps = vec![notify(list, hwnd, Note::Key(vk), Check::Answer), then(hwnd, Act::Pressed { vk, held })];
    seq::answering(ctx, steps, 0)
}

/// WM_CHAR: Ctrl と空白の後は文字を受け流して TRUE。他は、空白がフォーカスのある項目を選び、他の制御の文字は何もしない。
/// 文字で項目を探す入力は測っていない。
pub(super) fn typed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, character: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if let Some(left) = list.swallow.taken() {
        list.swallow = left;
        return Ok(Reply::Return(TRUE));
    }
    if character > u32::from(b' ') {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    if character != u32::from(b' ') {
        return Ok(Reply::Return(0));
    }
    let control = held(ctx).control;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let states = list.states();
    let pressed = keys::typed_space(Listing { states: &states, mark: list.mark, single: list.single, view: View::default() }, control);
    let steps = steps_of(list, hwnd, pressed);
    seq::answering(ctx, steps, 0)
}
