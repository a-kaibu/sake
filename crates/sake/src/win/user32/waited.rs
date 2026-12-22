//! メッセージを配らない待ち (quartz の IMediaEvent::WaitForCompletion) が、待ったスレッドの列に残すもの。
//!
//! Windows 実機 (docs/measured/quartz.md): DirectShow の待ちは、10 ミリ秒ごとに列の中を取り出さずに覗く。覗いた後で投函・WM_QUIT・
//! 期限の来たタイマが列に残っていれば、後の GetMessageA がそれに気付くよう、登録したメッセージ `AMUnblock` を呼んだスレッドへ
//! 投函する (前のものは取り除くので一つだけ)。その登録で最後のエラーは 0 になる。

use super::{Message, TickCount, User};
use crate::end::End;
use crate::win::cases::QuartzCase;
use crate::win::api::unsupported;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

/// 待ちの後で列を起こすメッセージの名前。
const UNBLOCK: &[u8] = b"AMUnblock";

/// 列を覗いた待ちの後始末。
///
/// # 契約
/// - 拒む: 待つ間に別のスレッドから送られて手続きへまだ渡していないメッセージがあれば関数 `api` の `Unsupported`。番号が尽きれば `Limit`
/// - 後: 呼んだスレッドの列に投函・WM_QUIT の印・期限の来たタイマのどれかがあれば、前の `AMUnblock` を取り除いて新しいものを一つ投函し、最後のエラーを 0 にする。どれも無ければ何も変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の `AMUnblock` を取り除いた後で止まる
pub(in crate::win) fn peeked(ctx: &mut Ctx<'_, '_, User>, api: &'static str) -> Result<(), End> {
    let (thread, now) = (ctx.thread(), ctx.now());
    let user = ctx.dll();
    let Some(queue) = user.queues.get(&thread) else { return Ok(()) };
    if !queue.incoming().is_empty() {
        return Err(unsupported(api, QuartzCase::SentWhileWaiting));
    }
    let due = user.timers.iter().any(|timer| timer.thread == thread && timer.due <= now);
    if !due && queue.posted().is_empty() && queue.quit().is_none() {
        return Ok(());
    }
    let message = super::atoms::message_number(api, ctx, UNBLOCK.to_vec())?;
    let queue = super::msg::queue(ctx.dll_mut(), thread)?;
    while let Some(at) = queue.posted().iter().position(|old| old.hwnd == 0 && old.message == message) {
        queue.remove_posted(at);
    }
    let pt = ctx.dll().desktop.cursor;
    let (user, _, env) = ctx.parts();
    super::msg::post(user, env, thread, Message { hwnd: 0, message, wparam: 0, lparam: 0, time: TickCount::at(now), pt })?;
    ctx.set_last_error(WinError::SUCCESS)
}
