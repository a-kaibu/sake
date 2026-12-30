//! キーと打った字 ([`super`])。決まりは [`sake_user32_core::listview::keyboard`]。

use sake::end::End;
use sake::host::Vk;
use sake::win::Reply;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::listview::keyboard::{self, Keyed};
use sake_user32_core::listview::keys::Held;
use sake_user32_core::listview::state::ListView;

use super::{act::steps, state::state_of};
use crate::User;
use crate::seq;
use crate::seq::Step;

/// LVN_KEYDOWN の答えを受けた後の段。
pub(super) fn pressed_key(list: &mut ListView, hwnd: Hwnd, keyed: Keyed) -> Vec<Step> {
    let todos = keyboard::key_answered(list, keyed);
    steps(list, hwnd, todos)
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
    let todos = keyboard::key_down(list, vk, held);
    let steps = steps(list, hwnd, todos);
    seq::answering(ctx, steps, 0)
}
