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

use kome::{Instant, ThreadId};

use super::{Hwnd, User};
use super::changes::{QS_KEY, QS_MOUSEBUTTON, QS_MOUSEMOVE, QS_PAINT, QS_TIMER};
use super::input::late;
use super::queue::Last;
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::{Reply, state};

#[cfg(kani)]
mod proofs;

/// 関数の表。
pub static APIS: [Api; 7] = [
    api!(User32, "GetDoubleClickTime", get_double_click_time),
    api!(User32, "GetInputState", get_input_state),
    api!(User32, "GetMessageExtraInfo", get_message_extra_info),
    api!(User32, "GetMessagePos", get_message_pos),
    api!(User32, "GetMessageTime", get_message_time),
    api!(User32, "GetQueueStatus", get_queue_status),
    api!(User32, "SetMessageExtraInfo", set_message_extra_info),
];

/// GetQueueStatus の知っている種類。
const KNOWN: u32 = 0x5DFF;

/// GetQueueStatus の答え: 列にあるもの `waiting` と新しいもの `fresh` のうち、尋ねた種類 `flags`。
///
/// # 契約
/// - 拒む: 知らない種類があれば `None` @kani(user_queue_status_flags)
/// - 後: 上位の語が列にあるもの、下位の語がそのうち新しいもの。どちらも尋ねた種類だけ @kani(user_queue_status_flags)
///
/// 篩型で絞らない: 印はどの値でも (重なりを見るだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
const fn status(flags: u32, waiting: u32, fresh: u32) -> Option<u32> {
    if flags & !KNOWN != 0 {
        return None;
    }
    Some((waiting & flags) << 16 | (fresh & flags))
}

/// `thread` の列に時刻 `now` にあるものの種類 (QS_*)。
///
/// # 契約
/// - 拒む: 列が無ければ内部の不変条件の違反
/// - 後: 列の持つもの ([`super::queue::Queue::waiting`])、まだ見ていない出せるタイマ、更新の領域のある見えるウィンドウの種類 @test(sake::guests queuestat::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&User, ThreadId, Instant) -> Result<u32, End>)]
fn waiting(user: &User, thread: ThreadId, now: Instant) -> Result<u32, End> {
    let queue = user.queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
    let timer = user.timers.iter().any(|timer| timer.thread == thread && timer.fires() <= now);
    let paint = user.windows.iter().any(|(hwnd, window)| window.thread == thread && !window.update.is_empty() && super::family::shown(user, *hwnd));
    Ok(queue.waiting() | if timer { QS_TIMER } else { 0 } | if paint { QS_PAINT } else { 0 })
}

/// `thread` の列に、最後に確かめた後で時刻 `now` までに入ったものの種類 (QS_*)。
///
/// # 契約
/// - 拒む: 列が無ければ内部の不変条件の違反
/// - 後: 列の立っている印、最後に確かめた後で出せるようになったタイマ、まだ見ていない更新の領域のある見えるウィンドウの種類 @test(sake::guests queuestat::the_default_host_matches_windows) @test(sake::guests msgwait::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&User, ThreadId, Instant) -> Result<u32, End>)]
pub(super) fn fresh(user: &User, thread: ThreadId, now: Instant) -> Result<u32, End> {
    let changes = user.queues.get(&thread).ok_or(state("メッセージの列が無い"))?.changes();
    let timer = user.timers.iter().any(|timer| timer.thread == thread && timer.fires() <= now && changes.timer(timer.fires()));
    let paint = user.windows.iter().any(|(hwnd, window)| window.thread == thread && window.update.fresh() && super::family::shown(user, *hwnd));
    Ok(changes.pending(u32::MAX) | if timer { QS_TIMER } else { 0 } | if paint { QS_PAINT } else { 0 })
}

/// `thread` の見えるウィンドウの更新の領域を見たとする (描き直しの新しい印を降ろす)。
///
/// # 契約
/// - 後: 見えるウィンドウの更新の領域が新しくない。領域は変えない @test(sake::guests inputstate::the_default_host_matches_windows)
/// - 変える: user.windows
///
/// 篩型で絞らない: スレッドはどれでも
#[flux_rs::spec(fn(&mut User, ThreadId))]
pub(super) fn painted_noticed(user: &mut User, thread: ThreadId) {
    // 見つけたウィンドウは表にあり、印が降りて次は見つからないので、繰り返しは終わる。
    while let Some(hwnd) = freshly_painted(user, thread) {
        if let Some(update) = user.windows.get_mut(&hwnd).map(|window| &mut window.update) {
            update.noticed();
        }
    }
}

/// 更新の領域が新しい、`thread` の見えるウィンドウの一つ。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 更新の領域の新しい印がある見えるウィンドウ @test(sake::guests inputstate::the_default_host_matches_windows)
///
/// 篩型で絞らない: スレッドはどれでも
#[flux_rs::spec(fn(&User, ThreadId) -> Option<Hwnd>)]
fn freshly_painted(user: &User, thread: ThreadId) -> Option<Hwnd> {
    for (hwnd, window) in &user.windows {
        if window.thread == thread && window.update.fresh() && super::family::shown(user, *hwnd) {
            return Some(*hwnd);
        }
    }
    None
}

/// # 契約
/// - 拒む: マウスの動きを尋ねたときにまだ積んでいない動き ([`late`]。動いた直後の印は Windows で測っていない) があるか、列を作れないか、最後のエラーを書けなければ `End`
/// - 後: 期限の来たマウスの動きを積んでから、[`status`] の答えで、尋ねた種類の新しい印を降ろす。知らない種類があれば何も降ろさず ERROR_INVALID_FLAGS で 0 @test(sake::guests queuestat::the_default_host_matches_windows) @test(sake::guests inputstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を作った後か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_queue_status(ctx: &mut Ctx<'_, '_, User>, (flags,): (u32,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    super::msg::ensure_queue_in(ctx, thread)?;
    let now = ctx.now();
    let (user, _, env) = ctx.parts();
    late::overdue(user, env)?;
    if flags & QS_MOUSEMOVE != 0 && late::awaited(user, thread) {
        return Err(unsupported("GetQueueStatus", User32Case::UnmeasuredQueueStatus));
    }
    let Some(answer) = status(flags, waiting(user, thread, now)?, fresh(user, thread, now)?) else {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    };
    super::msg::queue(user, thread)?.asked(flags, now);
    if flags & QS_PAINT != 0 {
        painted_noticed(user, thread);
    }
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: 列を作れなければ `End`
/// - 後: キーかボタンの新しい印があれば 1、無ければ 0。その二つの印を降ろす。最後のエラーは変えない @test(sake::guests inputstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を作る途中で止まる
fn get_input_state(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    super::msg::ensure_queue_in(ctx, thread)?;
    let now = ctx.now();
    let queue = super::msg::queue(ctx.dll_mut(), thread)?;
    let found = queue.changes().pending(QS_KEY | QS_MOUSEBUTTON) != 0;
    queue.asked(QS_KEY | QS_MOUSEBUTTON, now);
    Ok(Reply::Return(if found { TRUE } else { FALSE }))
}

/// 呼んだスレッドが最後に取り出したメッセージの値。
///
/// # 契約
/// - 後: 最後の値。列が無いかまだ取り出していなければどれも 0 @test(sake::guests msgstate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&Ctx<User>) -> Last)]
fn last(ctx: &Ctx<'_, '_, User>) -> Last {
    ctx.dll().queues.get(&ctx.thread()).map_or_default(|queue| queue.last)
}

/// # 契約
/// - 拒む: なし
/// - 後: 最後に取り出したメッセージの時刻 ([`last`])。最後のエラーは変えない @test(sake::guests msgstate::the_default_host_matches_windows)
/// - 変える: なし
fn get_message_time(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(last(ctx).time))
}

/// # 契約
/// - 拒む: なし
/// - 後: 最後に取り出したメッセージの位置 (下位の語が横、上位の語が縦) ([`last`])。最後のエラーは変えない @test(sake::guests msgstate::the_default_host_matches_windows)
/// - 変える: なし
fn get_message_pos(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(last(ctx).pos))
}

/// # 契約
/// - 拒む: なし
/// - 後: 最後に取り出したメッセージの追加の語か、その後で SetMessageExtraInfo が置いた値 ([`last`])。最後のエラーは変えない @test(sake::guests msgstate::the_default_host_matches_windows) @test(sake::guests inputextra::the_default_host_matches_windows)
/// - 変える: なし
fn get_message_extra_info(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(last(ctx).extra))
}

/// # 契約
/// - 拒む: 列を作れなければ `End`
/// - 後: 追加の語を `value` にして前の値を返す。最後のエラーは変えない @test(sake::guests msgstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn set_message_extra_info(ctx: &mut Ctx<'_, '_, User>, (value,): (u32,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    super::msg::ensure_queue_in(ctx, thread)?;
    let queue = super::msg::queue(ctx.dll_mut(), thread)?;
    Ok(Reply::Return(queue.last.put_extra(value)))
}

/// # 契約
/// - 拒む: なし
/// - 後: 二度押しの時間 500 ミリ秒 (取り出しが二度押しを決める時間と同じ)。最後のエラーは変えない @test(sake::guests msgstate::the_default_host_matches_windows)
/// - 変える: なし
const fn get_double_click_time(_: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(super::retrieve::DOUBLE_CLICK_TIME))
}
