//! APC (非同期の手続きの呼び出し、kernel32 の `QueueUserAPC`) と、それを受ける警告可能な待ち。
//!
//! Windows 実機 (guest/apcwait.golden) で測った規則:
//! - 積んだ手続きは、積んだスレッドが警告可能に待つときに、積んだ順に全て呼ばれ、待ちは WAIT_IO_COMPLETION (0xC0) を返す。待つ物が
//!   合図していても手続きが先で、合図は取らない (signaled)。手続きの中で積んだものも続けて呼ぶ (nested requeue)。
//! - 待つハンドルと数の誤りは手続きより先に見つかり、積んだものは残る (queue bad)。
//! - 始まっていないスレッドに積んだ手続きは、開始関数の前に呼ばれる (other resumed)。
//!
//! 警告可能な待ちは [`listen`] の返す [`Alert`] でしか始められず、[`listen`] は積まれた手続きを先に配るので、手続きを残したまま
//! 警告可能に待つことは書けない。

use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use kome::{Instant, Kernel, Refusal, ThreadId};
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_save::Save;

use crate::end::End;
use crate::guest::Va;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::Ctx;
use crate::win::error::WAIT_IO_COMPLETION;
use crate::win::leaf::Loans;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::ports::{self, Want};
use crate::win::kernel32::waitable::{Rang, Reached};
use crate::win::{Core, Env, Pending, Reply, Windows, state};

/// 積まれた一つの手続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Apc {
    /// 呼ぶ番地。
    #[save(1)]
    pub routine: Va,
    /// 渡す値。
    #[save(2)]
    pub data: u32,
    /// 待機可能タイマの完了の手続きなら、積んだタイマ。
    #[save(3, absent = None)]
    pub timer: Option<Rang>,
}

/// スレッドごとの積まれた手続き。
#[derive(Debug, Default, Save)]
pub struct Apcs {
    /// 積んだ順の列 (空の列は置かない)。
    #[save(1)]
    queues: BTreeMap<ThreadId, VecDeque<Apc>>,
    /// 警告可能な待ちを中断したスレッド ([`Windows::deliver_stirred`] がすぐに手続きを配る)。
    #[save(skip = Vec::new())]
    pub stirred: Vec<ThreadId>,
}

impl Apcs {
    /// `thread` の列の終わりに積む。
    ///
    /// # 契約
    /// - 後: `thread` の次に取り出すものの並びの終わりが `apc` になる @test(sake::guests apcwait::the_default_host_matches_windows)
    pub fn push(&mut self, thread: ThreadId, apc: Apc) {
        self.queues.entry(thread).or_default().push_back(apc);
    }

    /// タイマ `rang` の完了の手続き `routine` を `thread` の列の終わりに積む。
    pub(super) fn ring(&mut self, thread: ThreadId, (routine, argument): (Va, u32), rang: Rang) {
        self.push(thread, Apc { routine, data: argument, timer: Some(rang) });
    }

    /// `thread` の最も古いものを取り出す。
    ///
    /// # 契約
    /// - 拒む: 積まれたものが無ければ `None`
    /// - 後: 最も古いものを返し、列から除く @test(sake::guests apcwait::the_default_host_matches_windows)
    fn pop(&mut self, thread: ThreadId) -> Option<Apc> {
        let queue = self.queues.get_mut(&thread)?;
        let apc = queue.pop_front();
        if queue.is_empty() {
            self.queues.remove(&thread);
        }
        apc
    }

    /// 終わったスレッド `thread` に積まれたものを捨てる。
    ///
    /// # 契約
    /// - 後: `thread` に積まれたものは無い @test(sake::guests apcwait::the_default_host_matches_windows)
    pub(in crate::win) fn forget(&mut self, thread: ThreadId) {
        self.queues.remove(&thread);
    }
}

/// 積まれた手続きを全て呼んだ後の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Delivered {
    /// スレッドの開始関数へ移る。
    #[save(1)]
    Started,
    /// 待ちの関数の WAIT_IO_COMPLETION。
    #[save(2)]
    Waited,
    /// 完了ポートの知らせを受ける関数の失敗。
    #[save(3)]
    Received(#[save(1)] Want),
}

/// `thread` に積まれた最も古い手続きを呼ぶ答え。
///
/// # 契約
/// - 拒む: 積まれたものが無ければ `None`
/// - 後: 最も古いものを渡す値で呼び、戻れば [`returned`] へ続く @test(sake::guests apcwait::the_default_host_matches_windows)。止めたか設定し直したタイマのものは呼ばずに捨てる @test(sake::guests timerapc::the_default_host_matches_windows)
pub fn next((kernel32, core, env): (&mut Kernel32, &mut Core, &mut Env<'_>), thread: ThreadId, delivered: Delivered) -> Option<Reply> {
    loop {
        let Apc { routine, data, timer } = kernel32.apcs.pop(thread)?;
        let mut args = vec![Arg::Value(data)];
        if let Some(rang) = timer {
            if !kernel32.waitables.deliver(&rang, &core.cycles) {
                continue;
            }
            let time = filetime(env.host.wall().utc, env.kernel.now(), rang.at);
            let [low, high] = [time & 0xFFFF_FFFF, time >> 32].map(u32::clamped);
            args.extend([Arg::Value(low), Arg::Value(high)]);
        }
        return Some(Reply::Call(Callback { target: routine.get(), args, then: Then::Apcs(delivered) }));
    }
}

/// 仮想時刻が `now` で壁時計が `wall` のときの、過ぎた仮想時刻 `at` の壁時計 (1601 年からの 100 ナノ秒)。
const fn filetime(wall: u64, now: Instant, at: Instant) -> u64 {
    wall.saturating_sub(now.nanos().saturating_sub(at.nanos()) / 100)
}

/// 警告可能に待つスレッド `thread` に積まれた手続きを呼ぶ答え ([`Ctx::deliver_apcs`])。
///
/// # 契約
/// - 拒む: 積まれたものが無ければ `None`
/// - 後: [`next`] の答えで、戻った後は WAIT_IO_COMPLETION @test(sake::guests msgwaitex::the_default_host_matches_windows)
pub(in crate::win) fn waiting_thread(parts: (&mut Kernel32, &mut Core, &mut Env<'_>), thread: ThreadId) -> Option<Reply> {
    next(parts, thread, Delivered::Waited)
}

/// 始まるスレッド `thread` の、開始関数へ移る答え。
///
/// # 契約
/// - 後: 積まれた手続きがあれば全て呼んでから、無ければすぐに開始関数へ移る @test(sake::guests apcwait::the_default_host_matches_windows)
pub(in crate::win) fn started(parts: (&mut Kernel32, &mut Core, &mut Env<'_>), thread: ThreadId) -> Reply {
    next(parts, thread, Delivered::Started).absent(Absent::Empty, Reply::Return(0))
}

/// 手続きが戻った後。
///
/// # 契約
/// - 拒む: 答えを書けなければ `End`
/// - 後: 残りがあれば (呼ぶ間に積まれたものも) 次を呼ぶ。無ければ、始まるスレッドは開始関数へ移り、待ちは WAIT_IO_COMPLETION、完了ポートは [`ports::alerted`] の答え @test(sake::guests apcwait::the_default_host_matches_windows)
pub(in crate::win) fn returned(ctx: &mut Ctx<'_, '_, Kernel32>, delivered: Delivered) -> Result<Reply, End> {
    let thread = ctx.thread();
    if let Some(reply) = next(ctx.parts(), thread, delivered) {
        return Ok(reply);
    }
    match delivered {
        Delivered::Started => Ok(Reply::Return(0)),
        Delivered::Waited => Ok(Reply::Return(WAIT_IO_COMPLETION)),
        Delivered::Received(want) => ports::alerted(ctx, want),
    }
}

/// 警告可能な待ち `pending` が、手続きを積まれて中断された。
///
/// # 契約
/// - 拒む: 警告可能に待てない待ちか、積まれた手続きが無ければ内部の不変条件の違反
/// - 後: 待ちの続きを忘れ (mutex とポートの待つものから外れ)、積まれた手続きを呼ぶ @test(sake::guests apcwait::the_default_host_matches_windows)
pub(in crate::win) fn interrupted(ctx: &mut Ctx<'_, '_, Kernel32>, pending: Pending) -> Result<Reply, End> {
    let thread = ctx.thread();
    let delivered = match pending {
        Pending::Wait | Pending::Sleep => Delivered::Waited,
        Pending::Mutex { key } => {
            super::mutex::left_waiting(ctx.dll_mut(), key)?;
            Delivered::Waited
        }
        Pending::Many => {
            super::waitmany::forget(ctx.dll_mut(), thread)?;
            Delivered::Waited
        }
        Pending::Port { port, want } => {
            if !ctx.dll_mut().ports.leave(thread, port) {
                return Err(state("中断されたスレッドがポートで待っていない"));
            }
            Delivered::Received(want)
        }
        Pending::Section { .. } | Pending::Park { .. } | Pending::Overlapped { .. } | Pending::Pipe { .. } | Pending::PipeName | Pending::FileLock { .. } | Pending::Loader { .. } | Pending::Heap { .. } | Pending::Service | Pending::Leaf(_) | Pending::Transfer { .. } | Pending::Whole { .. } => {
            return Err(state("中断を受け付けない待機が中断された"));
        }
    };
    next(ctx.parts(), thread, delivered).ok_or(state("中断した待ちに配る手続きが無い"))
}

/// 手続きを積んだスレッド `thread` が警告可能に待っていれば、待ちを中断する。中断したかを返す。
pub fn stir(kernel: &mut Kernel, thread: ThreadId) -> Result<bool, End> {
    match kernel.interrupt_wait(thread) {
        Ok(()) => Ok(true),
        Err(kome::Error::Refused(Refusal::NotWaiting | Refusal::NotInterruptible)) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

impl Windows {
    /// 期限の来たタイマの完了の手続きを、設定したスレッドに積む。警告可能に待っていれば、待ちを解いて呼ぶ。動いているプロセスは、そのスレッドの
    /// プロセスであること。
    pub(crate) fn ring(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, reached: Reached) -> Result<(), End> {
        let Reached { thread, routine, argument, rang } = reached;
        self.own.kernel32.apcs.ring(thread, (routine, argument), rang);
        if stir(env.kernel, thread)? {
            self.wait_done(loans, env, thread, kome::WaitOutcome::Interrupted)?;
        }
        Ok(())
    }

    /// 手続きを積まれて待ちを中断したスレッドへ、手続きを配る。
    ///
    /// # 契約
    /// - 拒む: [`Windows::wait_done`] の拒むもの
    /// - 後: 中断した全てのスレッドが手続きへ移って実行待ちになる (無ければ何もしない) @test(sake::guests apcwait::the_default_host_matches_windows)
    pub(in crate::win) fn deliver_stirred(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>) -> Result<(), End> {
        while let Some(thread) = self.own.kernel32.apcs.stirred.pop() {
            self.wait_done(loans, env, thread, kome::WaitOutcome::Interrupted)?;
        }
        Ok(())
    }
}

