//! ボタンが離れるのを待つ一覧の輪 ([`super`])。

use kome::ThreadId;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;

use super::press::Press;
use super::{Act, state_of, then, WM_MOUSEMOVE, WM_RBUTTONUP, API};
use crate::User;
use crate::cases::User32Case;
use crate::inherited::Inherited;
use crate::input::{WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP};
use crate::message::{Filter, Message, Target as Wanting};
use crate::msg::Dispatcher;
use crate::retrieve::{How, Out, Retrieve};
use crate::seq::{self, Done};

const VK_ESCAPE: u32 = 0x1B;
/// 他のボタンのメッセージの終わり (WM_MOUSEWHEEL の手前)。
const WM_MBUTTONDBLCLK: u32 = 0x0209;

/// ボタンが離れるのを待つ一覧の、取り出しへ進む。待つものが無ければ 0。
///
/// # 契約
/// - 拒む: 取り出しの拒むもの
/// - 後: 待つ押し方があれば取り出し、無ければ 0 を返す @test(sake::guests listclick::the_default_host_matches_windows)
pub(crate) fn awaiting(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let waits = matches!(ctx.dll().inherited.get(&hwnd), Some(Inherited::List(list)) if list.pressing.is_some());
    if !waits {
        return Ok(Reply::Return(0));
    }
    let filter = Filter { target: Wanting::Any, range: None };
    crate::retrieve::retrieve_with(ctx, thread, Retrieve::new(Out::Press(hwnd), filter, How::Get))
}

/// ボタンが離れるのを待つ間に取り出した `message`。
///
/// # 契約
/// - 拒む: 捕まえを失う、押した所からの移動 (ドラッグ)、他のボタン、Esc
/// - 後: 左か右のボタンが離れれば捕まえを放して残りの段を行い 0、他は宛先へ配って待ち続ける @test(sake::guests listclick::the_default_host_matches_windows)
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, message: Message) -> Result<Reply, End> {
    if !matches!(ctx.dll().inherited.get(&hwnd), Some(Inherited::List(list)) if list.pressing.is_some()) {
        return Ok(Reply::Return(0));
    }
    if ctx.dll().desktop.capture != Some(hwnd) {
        return Err(unsupported(API, User32Case::UnmeasuredControlMessage));
    }
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let Some(pressing) = list.pressing.as_ref() else {
        return Ok(Reply::Return(0));
    };
    // 待つボタンでなくても、離れたメッセージで輪は終わり、そのメッセージは配らない。
    if message.hwnd == hwnd.0 && matches!(message.message, WM_LBUTTONUP | WM_RBUTTONUP) {
        let Some(mut pressing) = list.pressing.take() else {
            return Ok(Reply::Return(0));
        };
        let mut steps = vec![then(hwnd, Act::Press(Press::Uncapture))];
        steps.append(&mut pressing.rest);
        return seq::run(ctx, thread, steps, Done::Value(0));
    }
    let moved = message.message == WM_MOUSEMOVE && (message.pt.x, message.pt.y) != (pressing.x, pressing.y);
    let pressed = (WM_LBUTTONDOWN..=WM_MBUTTONDBLCLK).contains(&message.message);
    let escaped = message.message == WM_KEYDOWN && message.wparam == u64::from(VK_ESCAPE);
    if moved || pressed || escaped {
        return Err(unsupported(API, User32Case::UnmeasuredControlMessage));
    }
    if message.message == WM_MOUSEMOVE {
        return awaiting(ctx, thread, hwnd);
    }
    match crate::msg::dispatch(ctx, message, Dispatcher::Press(hwnd))? {
        Reply::Return(_) => awaiting(ctx, thread, hwnd),
        reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
    }
}
