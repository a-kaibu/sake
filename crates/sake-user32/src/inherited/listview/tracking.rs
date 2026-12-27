//! ボタンが離れるのを待つ一覧の輪 ([`super`])。

use kome::ThreadId;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;

use super::press::Press;
use super::{Act, state_of, then, API};
use crate::User;
use crate::cases::User32Case;
use crate::inherited::Inherited;
use crate::input::WM_KEYDOWN;
use crate::message::{Filter, Message, Target as Wanting};
use crate::msg::Dispatcher;
use crate::retrieve::{How, Out, Retrieve};
use crate::seq::{self, Done, Step};
use sake_geom::Point;
use sake_user32_core::listview::drag::{self, Grip, Taken, Waiting};
use sake_user32_core::listview::mouse::Button;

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
/// - 拒む: 捕まえを失う、[`drag::waiting`] の測っていないメッセージ
/// - 後: 左か右のボタンが離れれば捕まえを放して残りの段を行い 0、境を越えて動けば捕まえを放してドラッグの段を行い 0、キーと他は
///   宛先へ配って待ち続ける @test(sake::guests listclick::the_default_host_matches_windows) @test(sake::guests listdrag::the_default_host_matches_windows)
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
    let button = if pressing.right { Button::Right } else { Button::Left };
    let grip = Grip { button, at: Point { x: pressing.x, y: pressing.y }, draggable: pressing.drag.is_some() };
    let taken = Taken { message: message.message, own: message.hwnd == hwnd.0, pt: Point { x: message.pt.x, y: message.pt.y } };
    match drag::waiting(grip, taken) {
        // 待つボタンでなくても、離れたメッセージで輪は終わり、そのメッセージは配らない。
        Waiting::Release => {
            let Some(pressing) = list.pressing.take() else {
                return Ok(Reply::Return(0));
            };
            uncapture(ctx, thread, hwnd, pressing.rest)
        }
        Waiting::Drag => {
            let Some(steps) = list.pressing.take().and_then(|pressing| pressing.drag) else {
                return Ok(Reply::Return(0));
            };
            uncapture(ctx, thread, hwnd, steps)
        }
        Waiting::Stay => awaiting(ctx, thread, hwnd),
        Waiting::Dispatch => {
            if message.message == WM_KEYDOWN {
                crate::input::api::translate(ctx, message)?;
            }
            match crate::msg::dispatch(ctx, message, Dispatcher::Press(hwnd))? {
                Reply::Return(_) => awaiting(ctx, thread, hwnd),
                reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
            }
        }
        Waiting::Unmeasured => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

/// 捕まえを放して、段 `rest` を行う。
fn uncapture(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, rest: Vec<Step>) -> Result<Reply, End> {
    let mut steps = vec![then(hwnd, Act::Press(Press::Uncapture))];
    steps.extend(rest);
    seq::run(ctx, thread, steps, Done::Value(0))
}
