//! 列の状態と、最後に取り出したメッセージの値を尋ねる関数 (GetQueueStatus・GetInputState・GetMessageTime・GetMessagePos・GetMessageExtraInfo・
//! SetMessageExtraInfo・GetDoubleClickTime)。
//!
//! Windows 実機 (guest/msgstate.golden・queuestat.golden・inputstate.golden・inputscan.golden) で測った規則:
//! - GetQueueStatus の上位の語は列に今あるものの種類、下位の語はその種類のうち最後に確かめた後で入ったもの ([`super::changes`]) で、尋ねた種類の
//!   新しい印だけを降ろす。知らない種類は 0 で ERROR_INVALID_FLAGS。他は最後のエラーを変えない。
//! - 出せるタイマは、取り除かずに見ても上位の語から消え、次の周期が来ればまた現れる (timer.first・unread)。
//! - 描き直しは、見えるウィンドウに更新の領域がある間ずっと上位の語にある。
//! - GetInputState は、キーかボタンの新しい印があれば 1 で、その二つを降ろす。GetQueueStatus で降ろした後は 0。
//! - 時刻・位置・追加の語は、取り出す (取り除かなくても) たびに替わる。まだ取り出していなければ 0。SetMessageExtraInfo は前の値を返す。

use sake_user32_core::queued;
use kome::{Instant, ThreadId};

use super::User;
use super::input::late;
use super::queue::Last;
use sake_user32_core::fixed;
use sake_user32_core::queue::calls;
use sake_user32_core::queuestatus::{self, GetQueueStatus, Seen, View};
use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::state;

#[cfg(kani)]
mod proofs;

/// 関数の表。
pub static APIS: [Api; 8] = [
    row!(User32, "GetCaretBlinkTime", pure(crate::desktop::nothing) fixed::get_caret_blink_time, crate::frame::FirstUse::SIZED),
    row!(User32, "GetDoubleClickTime", pure(crate::desktop::nothing) fixed::get_double_click_time),
    row!(User32, "GetInputState", narrow step(crate::msg::queued::queuing) queued::GetInputState<crate::seq::Step>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetMessageExtraInfo", pure(last) calls::get_message_extra_info),
    row!(User32, "GetMessagePos", pure(last) calls::get_message_pos),
    row!(User32, "GetMessageTime", pure(last) calls::get_message_time),
    row!(User32, "GetQueueStatus", narrow step(status_view) GetQueueStatus<crate::seq::Step>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SetMessageExtraInfo", narrow step(crate::msg::queued::queuing) queued::SetMessageExtraInfo<crate::seq::Step>, crate::frame::FirstUse::UNMEASURED),
];

/// `thread` の列に時刻 `now` にあるものの種類 (QS_*)。
///
/// # 契約
/// - 拒む: 列が無ければ内部の不変条件の違反
/// - 後: 列の持つもの ([`super::queue::Queue::waiting`])、まだ見ていない出せるタイマ、更新の領域のある見えるウィンドウの種類 @test(sake::guests queuestat::the_default_host_matches_windows)
pub(super) fn waiting(user: &User, thread: ThreadId, now: Instant) -> Result<u32, End> {
    Ok(seen(user, thread, now)?.waiting())
}

/// `thread` の列に、最後に確かめた後で時刻 `now` までに入ったものの種類 (QS_*)。
///
/// # 契約
/// - 拒む: 列が無ければ内部の不変条件の違反
/// - 後: 列の立っている印、最後に確かめた後で出せるようになったタイマ、まだ見ていない更新の領域のある見えるウィンドウの種類 @test(sake::guests queuestat::the_default_host_matches_windows) @test(sake::guests msgwait::the_default_host_matches_windows)
pub(super) fn fresh(user: &User, thread: ThreadId, now: Instant) -> Result<u32, End> {
    Ok(seen(user, thread, now)?.fresh())
}

/// `thread` の見えるウィンドウの更新の領域を見たとする ([`queuestatus::painted_noticed`])。
pub(super) fn painted_noticed(user: &mut User, thread: ThreadId) {
    let User { windows, paints, .. } = user;
    queuestatus::painted_noticed(windows, paints, thread);
}

/// 列の種類を数えるのに読むもの。
fn seen(user: &User, thread: ThreadId, now: Instant) -> Result<Seen<'_, crate::seq::Step>, End> {
    let queue = user.queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
    Ok(Seen { queue, timers: &user.timers, windows: &user.windows, paints: &user.paints, thread, now })
}

/// # 契約
/// - 後: 最後の値。列が無いかまだ取り出していなければどれも 0 @test(sake::guests msgstate::the_default_host_matches_windows)
fn last(ctx: &Ctx<'_, '_, User>) -> Last {
    ctx.dll().queues.get(&ctx.thread()).map_or_default(|queue| queue.last)
}

/// GetQueueStatus の借りる状態。
fn status_view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a, crate::seq::Step> {
    let (thread, now) = (ctx.thread(), ctx.now());
    let user = ctx.dll_mut();
    let awaited = late::awaited(user, thread);
    let User { queues, timers, windows, paints, .. } = user;
    View { queues, timers, windows, paints, thread, now, awaited }
}
