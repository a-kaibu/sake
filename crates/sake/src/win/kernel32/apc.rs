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

use sake_kernel32_core::ticks::{Past, filetime_at, return_words_64};
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use kome::{Kernel, Refusal, ThreadId};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::end::End;
use crate::guest::Va;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::leaf::Loans;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::ports::Want;
use crate::win::kernel32::waitable::{Rang, Reached};
use crate::win::{Core, Env, Reply, Windows};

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

/// 積まれていた手続きの、これから呼ぶ一つ。
#[must_use]
pub(in crate::win) struct Picked {
    routine: Va,
    args: Vec<Arg>,
}

impl Picked {
    /// 呼んで、戻ったら `then` へ続く答え。
    pub(in crate::win) fn call(self, then: Then) -> Reply {
        Reply::Call(Callback { target: self.routine.get(), args: self.args, then })
    }
}

/// `thread` に積まれた最も古い手続きを取り出す。
///
/// # 契約
/// - 拒む: 積まれたものが無ければ `None`
/// - 後: 止めたか設定し直したタイマのものは捨て、残る最も古いものを渡す値と一緒に返す @test(sake::guests apcwait::the_default_host_matches_windows) @test(sake::guests timerapc::the_default_host_matches_windows)
pub(in crate::win) fn pick((kernel32, core, env): (&mut Kernel32, &mut Core, &mut Env<'_>), thread: ThreadId) -> Option<Picked> {
    loop {
        let Apc { routine, data, timer } = kernel32.apcs.pop(thread)?;
        let mut args = vec![Arg::Value(data)];
        if let Some(rang) = timer {
            if !kernel32.waitables.deliver(&rang, &core.cycles) {
                continue;
            }
            let time = filetime_at(Past { wall: env.host.wall().utc, now: env.kernel.now().nanos(), at: rang.at.nanos() });
            let (low, high) = return_words_64(time);
            args.extend([Arg::Value(low), Arg::Value(high)]);
        }
        return Some(Picked { routine, args });
    }
}

/// [`pick`] の手続きを呼び、戻れば `returned` (kernel32 の葉) へ続く答え。積まれたものが無ければ `None`。
pub fn next(parts: (&mut Kernel32, &mut Core, &mut Env<'_>), thread: ThreadId, delivered: Delivered) -> Option<Reply> {
    pick(parts, thread).map(|picked| picked.call(Then::Apcs(delivered)))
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

