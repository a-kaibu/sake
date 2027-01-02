//! 列の終わり。

use kome::ThreadId;
use sake::end::End;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::Reply;
use sake_user32_core::longs::sign_extended;

use super::focus::focus_after_activation;
use super::{Done, next};
use crate::User;

/// 列を送り終えた。
pub(super) fn finish(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, done: Done) -> Result<Reply, End> {
    match done {
        Done::Value(value) => match ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).filter(|below| below.calling) {
            Some(below) => {
                below.calling = false;
                next(ctx, thread)
            }
            None => Ok(Reply::Return(value)),
        },
        Done::LongPtr(value) => Ok(Reply::Return64(sign_extended(value))),
        Done::Retrieve(retrieve) => crate::retrieve::resumed(ctx, thread, retrieve),
        Done::Destroy(it) => crate::destroy::resume(ctx, it),
        Done::Refocus(hwnd) => focus_after_activation(ctx, thread, hwnd),
        Done::BeginPaint(painting) => crate::paint::begin_paint_done(ctx, painting),
        Done::MenuBar(placing) => crate::menu::placed(ctx, placing),
        Done::ModalBegin(hwnd) => crate::dialog::modal::begin(ctx, thread, hwnd),
        Done::DialogFocus { hwnd, visible, woken } => crate::dialog::show::focused(ctx, thread, hwnd, visible, woken),
        Done::DialogShow(hwnd) => crate::dialog::show::start(ctx, thread, hwnd),
        Done::Modal(hwnd) => crate::dialog::modal::next(ctx, thread, hwnd),
        Done::DialogItem(hwnd) => crate::dialog::children::built(ctx, thread, hwnd),
        Done::Menu => crate::menu::tracking::advance(ctx, thread),
        Done::Press(hwnd) => crate::control::pressing::awaiting(ctx, thread, hwnd),
        Done::OpenDialog => crate::dialog::owner::open(ctx, thread),
        Done::RenderingLost { hwnd, wparam, caller } => crate::api::deliver(ctx, hwnd, crate::defproc::WM_DWMNCRENDERINGCHANGED, Arg::Value(wparam), Arg::Value(0), caller.then()),
        Done::MenuRect(relaying) => crate::menu::rect::relaid(ctx, relaying),
    }
}
