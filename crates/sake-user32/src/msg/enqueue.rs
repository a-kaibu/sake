//! 投函したメッセージを列へ積む ([`super`])。

use kome::ThreadId;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::TRUE;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::message::signed;
use sake_user32_core::posted::{Posted, point};

use super::post;
use crate::seq::Words;
use crate::{Message, TickCount, User};

/// `hwnd` 宛ての `words` を今の時刻と投函の pt で `thread` の列へ積んで TRUE。
pub(super) fn enqueue(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, Words { message, wparam, lparam }: Words) -> Result<Reply, End> {
    let time = TickCount::at(ctx.now());
    let pt = point(Posted { message, lparam }, ctx.dll().desktop.cursor);
    let (user, _, env) = ctx.parts();
    post(user, env, thread, Message { hwnd: hwnd.0, message, wparam: u64::from(wparam), lparam: signed(lparam), time, pt })?;
    Ok(Reply::Return(TRUE))
}
