//! `MsgWaitForMultipleObjects` と `WaitMessage` (user32)。Inno Setup の起動役 (体験版 c02c) は子のプロセスを起こした後、PeekMessageA で
//! 列を空にしては `MsgWaitForMultipleObjects(1, &process, FALSE, INFINITE, QS_ALLINPUT)` で子の終わりか新しい入力を待つ。
//!
//! Windows 実機 (guest/msgwait.golden) で測った規則:
//! - 待つ種類が QS_SENDMESSAGE を含み、別のスレッドから送られて手続きへまだ渡していないメッセージの新しい印があれば WAIT_OBJECT_0 + nCount
//!   (sent.first・sent.again)。含まなければ数えず (guest/msgwaitall.golden の sent.*)、GetQueueStatus で印を降ろした後は解けない
//!   (guest/queuestat.golden の sent.waiting)。
//! - 待つ種類はどのビットでもよく、知らないビットもエラーにしない (guest/inputscan.golden の mask)。
//! - 最後に確かめた後で入った入力 ([`super::changes`]) が待つ種類と重なれば、シグナルの対象があっても先に
//!   WAIT_OBJECT_0 + nCount (event.both)。
//! - fWaitAll が FALSE なら、次にシグナルの対象の最も前のもの (event.only)。TRUE なら、全ての対象がシグナルで、かつ
//!   新しい入力があるときだけ WAIT_OBJECT_0 (all.both。片方だけなら all.signal・all.message は期限切れ)。どちらが先に
//!   揃っても良く (guest/msgwaitall.golden の block.*)、対象が無ければ入力だけを待つ (now.none.*)。期限が切れれば、
//!   シグナルの自動のイベントも取らない (two.one.kept)。
//! - 「全て」の待ちは列の合図も一つの対象として待つ。新しい入力があって対象の揃わないまま期限が切れると、合図は立ったまま残り、
//!   列を空にしても消えない。残った合図は次の待ちを、新しい入力の無いまま一度だけ解く (late.signal・stale.* と、guest/msgwait.golden の
//!   sent.postonly)。「どれか」の待ちはシグナルの対象を先に見て、合図は取られるまで残る。
//! - 期限が来れば WAIT_TIMEOUT。NULL のハンドルは ERROR_INVALID_HANDLE で WAIT_FAILED。他は最後のエラーを変えない。
//!
//! `WaitMessage` は、対象も期限も無く QS_ALLINPUT を待つのと同じ時に解け、いつも TRUE を返す。最後のエラーは変えない
//! (Windows 実機 guest/waitmsg.golden。動画を再生する体験版 7766 が、PeekMessageA で列を空にしては呼ぶ)。

use kome::{Deadline, Instant, Interruptible, ObjectId, ThreadId, WaitMode, WaitOutcome, WaitStart};

use super::changes::{QS_ALLINPUT, QS_TIMER};
use super::msgstate::fresh;
use super::User;
use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::{WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError};
use crate::win::kernel32::wait::{Unwaitable, Waitable, deadline_after, waitable};
use crate::win::{Pending, Reply, state};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(User32, "MsgWaitForMultipleObjects", msg_wait_for_multiple_objects),
    api!(User32, "WaitMessage", wait_message),
];

/// 名前 (拒むとき)。
const API: &str = "MsgWaitForMultipleObjects";

/// 一度の呼び出しで待ちを始め直す回数の上限 (列の合図が新しい入力の無いまま解けるたびに始め直す)。
const RETRIES: u32 = 8;

/// 待てる対象の数の上限 (MAXIMUM_WAIT_OBJECTS - 1。列の合図の分を除く)。
const MOST_OBJECTS: u32 = 63;

/// 待つ関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caller {
    /// MsgWaitForMultipleObjects。
    MsgWait,
    /// WaitMessage。
    WaitMessage,
}

impl Caller {
    /// 新しい入力があるときの、`count` 個の対象を待つ呼び出しの答え。
    ///
    /// # 契約
    /// - 後: MsgWaitForMultipleObjects は WAIT_OBJECT_0 + `count`、WaitMessage は TRUE @kani(user_wait_message_answer) @test(the_callers_answer_as_measured)
    ///
    /// 篩型で絞らない: 数はどの値でも (足すだけ)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    pub(super) const fn input(self, count: u32) -> u32 {
        match self {
            Caller::MsgWait => WAIT_OBJECT_0.saturating_add(count),
            Caller::WaitMessage => TRUE,
        }
    }
}

/// 待っている続き。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MsgWait {
    /// 待つ対象 (列の合図を除く)。
    pub objects: Vec<ObjectId>,
    /// 全ての対象を待つか (fWaitAll)。
    pub all: bool,
    /// 期限。
    pub deadline: Deadline,
    /// 待つ入力の種類 (QS_*)。
    pub mask: u32,
    /// 待つ関数。
    pub caller: Caller,
}

impl MsgWait {
    /// 列の合図と一緒に「どれか」で待つ対象の数 (全てを待つなら、入力が入るまでは対象を待たないので 0)。
    ///
    /// # 契約
    /// - 拒む: 対象の数が 32 ビットに収まらなければ `End`
    /// - 後: 全てを待つなら 0、他は対象の数 @test(sake::guests msgwaitall::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 数はどの値でも (列の合図の位置と比べるだけ)
    #[flux_rs::spec(fn(&Self) -> Result<u32, End>)]
    fn watched(&self) -> Result<u32, End> {
        if self.all { Ok(0) } else { u32::try_from(self.objects.len()).map_err(|_| state("対象の数")) }
    }
}

/// `MsgWaitForMultipleObjects(nCount, pHandles, fWaitAll, dwMilliseconds, dwWakeMask)`。
///
/// # 契約
/// - 拒む: 64 個以上の対象・読めないハンドルの並び・同じ対象を二度・mutex と待ちを扱わないハンドルは `End`
/// - 後: [`evaluate`] の答え。無いハンドルなら ERROR_INVALID_HANDLE で WAIT_FAILED @test(sake::guests msgwait::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始める途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn msg_wait_for_multiple_objects(ctx: &mut Ctx<'_, '_, User>, (count, handles, all, millis, mask): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if count > MOST_OBJECTS {
        return Err(unsupported(API, User32Case::TooManyWaitObjects));
    }
    let len = usize::try_from(count).map_err(|_| state("対象の数"))?.saturating_mul(4);
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(handles), len).or_unsupported(API, User32Case::UnreadableWaitHandles)?;
    let mut objects = Vec::new();
    for word in bytes.as_chunks::<4>().0 {
        let handle = u32::from_le_bytes(*word);
        let object = match waitable(ctx.core(), handle)? {
            Waitable::Object(object) => object,
            Waitable::Mutex(_) => return Err(unsupported(API, User32Case::MsgWaitMutex)),
            Waitable::Refused(case) => return Err(unsupported(API, case)),
            Waitable::Failed(Unwaitable::Missing) => return ctx.fail(WinError::INVALID_HANDLE, WAIT_FAILED),
            Waitable::Failed(Unwaitable::Section | Unwaitable::Forbidden) => return Err(unsupported(API, User32Case::MsgWaitSection)),
        };
        if objects.contains(&object) {
            return Err(unsupported(API, User32Case::DuplicateWaitObject));
        }
        objects.push(object);
    }
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis);
    let thread = ctx.thread();
    evaluate(ctx, thread, MsgWait { objects, all: all != 0, deadline, mask, caller: Caller::MsgWait })
}

/// `WaitMessage()`。
///
/// # 契約
/// - 拒む: [`evaluate`] の拒むものは `End`
/// - 後: 最後に列を確かめた後の新しい入力か送られたメッセージがあれば、すぐに TRUE。無ければ入るまで待って TRUE。手続きは呼ばず、最後のエラーは変えない @test(sake::guests waitmsg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始める途中で止まる
fn wait_message(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    evaluate(ctx, thread, MsgWait { objects: Vec::new(), all: false, deadline: Deadline::Never, mask: QS_ALLINPUT, caller: Caller::WaitMessage })
}

/// 待ちが解けた。
///
/// # 契約
/// - 拒む: 続きが無い、中断されたか、続きを扱えなければ `End`
/// - 後: 対象の一つがシグナルなら WAIT_OBJECT_0 + その位置、全ての対象を待って全てがシグナルなら WAIT_OBJECT_0。列の合図か期限なら [`evaluate`] で確かめ直す @test(sake::guests msgwait::the_default_host_matches_windows) @test(sake::guests msgwaitall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始め直す途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (対象の数と比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, WaitOutcome) -> Result<Reply, End>)]
pub(crate) fn woken(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, outcome: WaitOutcome) -> Result<Reply, End> {
    let wait = ctx.dll_mut().msgwaits.remove(&thread).ok_or(state("列の待ちの続きが無い"))?;
    let now = ctx.now();
    super::msg::queue(ctx.dll_mut(), thread)?.read = super::hung::Read::at(now);
    let watched = wait.watched()?;
    match outcome {
        WaitOutcome::Signaled { index } if index < watched => Ok(Reply::Return(WAIT_OBJECT_0.saturating_add(index))),
        WaitOutcome::Signaled { .. } | WaitOutcome::TimedOut => evaluate(ctx, thread, wait),
        WaitOutcome::AllSignaled if wait.all => taken(ctx, thread),
        WaitOutcome::AllSignaled => Err(state("列の「どれか」の待ちが「すべて」で解けた")),
        WaitOutcome::Interrupted => Err(state("中断を受け付けない待機が中断された")),
    }
}

/// 今の列と対象を確かめ、答えるか待つ。
///
/// # 契約
/// - 拒む: 待ちを始められなければ `End`
/// - 後: 送られたメッセージか新しい入力があれば [`Caller::input`] (全てを待つなら、残った合図でも [`all_objects`] の答え)。次に、全てを待たなければシグナルの対象の位置、残った合図があれば取って [`Caller::input`]。期限が来ていれば WAIT_TIMEOUT。他は対象 (全てを待つなら無し) と列の合図と次のタイマの期限で待つ @test(sake::guests msgwait::the_default_host_matches_windows) @test(sake::guests msgwaitall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を作った後や待ちを始めた後で止まる
///
/// 篩型で絞らない: 待ちの中身はどの値でも (確かめるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, MsgWait) -> Result<Reply, End>)]
fn evaluate(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, wait: MsgWait) -> Result<Reply, End> {
    let count = u32::try_from(wait.objects.len()).map_err(|_| state("対象の数"))?;
    let watched = wait.watched()?;
    let input = wait.caller.input(count);
    for _ in 0..RETRIES {
        let now = ctx.now();
        super::msg::ensure_queue_in(ctx, thread)?;
        super::msg::queue(ctx.dll_mut(), thread)?.read = super::hung::Read::at(now);
        let (user, _, env) = ctx.parts();
        super::input::late::idle(user, env, thread)?;
        let fresh = fresh_input(ctx.dll(), thread, wait.mask, now)?;
        let queue = super::msg::queue(ctx.dll_mut(), thread)?;
        if wait.all && (fresh || queue.lit) {
            queue.lit = true;
            return all_objects(ctx, thread, wait);
        }
        if fresh {
            return Ok(Reply::Return(input));
        }
        let (wake, lit) = (queue.wake, queue.lit);
        let mut targets = if wait.all { Vec::new() } else { wait.objects.clone() };
        targets.push(wake);
        let timer = if wait.mask & QS_TIMER == 0 { None } else { next_timer(ctx.dll(), thread, now) };
        let until = match (wait.deadline, timer) {
            _ if lit => Deadline::At(now),
            (Deadline::At(due), Some(timer)) => Deadline::At(due.min(timer)),
            (Deadline::Never, Some(timer)) => Deadline::At(timer),
            (deadline, None) => deadline,
        };
        match or_limit(ctx.env().kernel.wait(thread, &targets, WaitMode::Any, until, Interruptible::No))? {
            Ok(WaitStart::Done(WaitOutcome::Signaled { index })) if index < watched => return Ok(Reply::Return(WAIT_OBJECT_0.saturating_add(index))),
            // 残った合図が解く。WaitMessage は解けても、新しい入力が無ければ待ち続ける。
            Ok(WaitStart::Done(WaitOutcome::Signaled { .. } | WaitOutcome::TimedOut)) if lit => {
                super::msg::queue(ctx.dll_mut(), thread)?.lit = false;
                if wait.caller == Caller::MsgWait {
                    return Ok(Reply::Return(input));
                }
            }
            Ok(WaitStart::Done(WaitOutcome::Signaled { .. })) => {}
            Ok(WaitStart::Done(WaitOutcome::TimedOut)) => {
                if let Deadline::At(due) = wait.deadline
                    && due <= ctx.now()
                    && !fresh_input(ctx.dll(), thread, wait.mask, ctx.now())?
                {
                    return Ok(Reply::Return(WAIT_TIMEOUT));
                }
            }
            Ok(WaitStart::Done(WaitOutcome::AllSignaled | WaitOutcome::Interrupted)) => return Err(state("「どれか」の待ちが他の答えで解けた")),
            Ok(WaitStart::Blocked) => {
                ctx.dll_mut().msgwaits.insert(thread, wait);
                super::msg::queue(ctx.dll_mut(), thread)?.read.wait();
                return Ok(Reply::Block(Pending::MsgWait));
            }
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(state("列の待ちが新しい入力の無いまま解け続けた"))
}

/// 「全て」の待ちが揃った。
///
/// # 契約
/// - 拒む: 列が無ければ `End`
/// - 後: 列の合図は取られて残らず、WAIT_OBJECT_0 @test(sake::guests msgwaitall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn taken(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<Reply, End> {
    super::msg::queue(ctx.dll_mut(), thread)?.lit = false;
    Ok(Reply::Return(WAIT_OBJECT_0))
}

/// 列の合図が立っているときに、全ての対象がシグナルになるのを待つ。
///
/// # 契約
/// - 前: `wait` は全ての対象を待ち、`thread` の列の合図は立っている @caller
/// - 拒む: 待ちを始められなければ `End`
/// - 後: 対象が無いか全てシグナルなら WAIT_OBJECT_0、期限が来ていれば何も取らずに WAIT_TIMEOUT、他は全ての対象を待つ @test(sake::guests msgwaitall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始めた後で止まる
///
/// 篩型で絞らない: 待ちの中身はどの値でも (対象を待つだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, MsgWait) -> Result<Reply, End>)]
fn all_objects(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, wait: MsgWait) -> Result<Reply, End> {
    if wait.objects.is_empty() {
        return taken(ctx, thread);
    }
    match or_limit(ctx.env().kernel.wait(thread, &wait.objects, WaitMode::All, wait.deadline, Interruptible::No))? {
        Ok(WaitStart::Done(WaitOutcome::AllSignaled)) => taken(ctx, thread),
        Ok(WaitStart::Done(WaitOutcome::TimedOut)) => Ok(Reply::Return(WAIT_TIMEOUT)),
        Ok(WaitStart::Done(WaitOutcome::Signaled { .. } | WaitOutcome::Interrupted)) => Err(state("「すべて」の待ちが他の答えで解けた")),
        Ok(WaitStart::Blocked) => {
            ctx.dll_mut().msgwaits.insert(thread, wait);
            super::msg::queue(ctx.dll_mut(), thread)?.read.wait();
            Ok(Reply::Block(Pending::MsgWait))
        }
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// `thread` の列に、待つ種類 `mask` の新しい入力か送られたメッセージがあるか。
///
/// # 契約
/// - 拒む: 列が無ければ `End`
/// - 後: `mask` の種類の新しい印 ([`fresh`]) があれば真。印は降ろさない @test(sake::guests msgwait::the_default_host_matches_windows) @test(sake::guests queuestat::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類と時刻はどの値でも (確かめるだけ)
#[flux_rs::spec(fn(&User, ThreadId, u32, Instant) -> Result<bool, End>)]
fn fresh_input(user: &User, thread: ThreadId, mask: u32, now: Instant) -> Result<bool, End> {
    Ok(wakes(fresh(user, thread, now)?, mask))
}

/// 新しい印 `fresh` が、種類 `mask` の待ちを解くか。
///
/// # 契約
/// - 後: 待つ種類と重なる印があれば真 @kani(user_msgwait_masks)
///
/// 篩型で絞らない: 印はどの値でも (重ねるだけ)
#[flux_rs::spec(fn(u32, u32) -> bool)]
const fn wakes(fresh: u32, mask: u32) -> bool {
    fresh & mask != 0
}

/// `thread` のタイマのうち、今 `now` より後に印の立つ最も早い時刻 ([`super::Timer::fires`])。
///
/// # 契約
/// - 拒む: `now` より後に印の立つタイマが無ければ `None`
/// - 後: `now` より後に印の立つ時刻のうち最も早いもの @test(sake::guests msgwait::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&User, ThreadId, Instant) -> Option<Instant>)]
fn next_timer(user: &User, thread: ThreadId, now: Instant) -> Option<Instant> {
    let mut first: Option<Instant> = None;
    for timer in &user.timers {
        let fires = timer.fires();
        if timer.thread == thread && fires > now {
            first = Some(first.map_or(fires, |best| best.min(fires)));
        }
    }
    first
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::Caller;

    #[test]
    fn the_callers_answer_as_measured() {
        assert_eq!((Caller::MsgWait.input(0), Caller::MsgWait.input(1), Caller::WaitMessage.input(0)), (0, 1, 1));
    }
}
