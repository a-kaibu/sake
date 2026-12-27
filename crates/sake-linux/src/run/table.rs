//! プロセスの表: 番号ごとのプロセスの様子と、表を読むだけで決まる問い。

use std::ops::{Deref, DerefMut};

use sake_linux_core::priority::Holder;
use sake_linux_core::schedule::{self, Idle};
use sake_ordered::BTreeMap;

use kome::{Instant, ProcessId, ThreadId};

use crate::calls::{Await, Request};
use crate::end::{End, Signal};
use crate::groups::Member;
use crate::mman::Waits;
use crate::signals::{ProcessSignals, Signals};
use crate::thread::{ProcessState, Thread};
use sake_linux_core::stat::Activity;

/// 途中で待っているシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pending {
    pub(super) request: Request,
    pub(super) waits: Waits,
}

/// 置いた実行ファイルと、それを動かすスレッド。
pub(super) struct Placed<C> {
    pub(super) cpu: C,
    pub(super) process: ProcessId,
    pub(super) thread: ThreadId,
}

/// 一つのプロセス。
pub(super) struct Task<C> {
    pub(super) placed: Placed<C>,
    pub(super) own: Thread,
    /// プロセスが持つもの。
    pub(super) process: ProcessState,
    pub(super) signals: Signals,
    pub(super) lease: Lease,
}

/// 親を止めて作ったプロセスが、メモリを手放すときに親へ返すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lease {
    /// 自分のメモリを持ち、待っている親は無い。
    Own,
    /// 自分のメモリを持ち、番号 `parent` が待っている。
    Waited { parent: u32 },
    /// 番号 `parent` のメモリを使っていて、その親が待っている。
    Borrowed { parent: u32 },
}

/// 番号ごとのプロセスの様子。
pub(super) enum Entry<C> {
    /// 順番が来れば進める。
    Ready(Task<C>),
    /// 子の終わりを待っている。
    Waiting(Task<C>, Await),
    /// 他のプロセスが進むまで、システムコールが終わらない。
    Blocked(Task<C>, Pending),
    /// 子がメモリを手放すのを待っている (vfork)。
    Suspended(Task<C>),
    /// 終わって、親が受け取るのを待っている。
    Ended { own: Thread, process: ProcessState, signals: Signals, end: End },
}

impl<C> Entry<C> {
    /// 終わっていないプロセスの置いたもの。
    pub(super) const fn placed(&mut self) -> Option<&mut Placed<C>> {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => Some(&mut task.placed),
            Entry::Ended { .. } => None,
        }
    }

    /// 利用者 `user` のプロセスなら、残っているシグナルの数。
    pub(super) const fn queued_by(&self, user: u32) -> usize {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => queued_of(&task.own, &task.process, &task.signals, user),
            Entry::Ended { own, process, signals, .. } => queued_of(own, process, signals, user),
        }
    }

    /// 終わっていないプロセスと、その進み具合。
    pub(super) const fn living(&mut self) -> Option<(Activity, &mut Task<C>)> {
        match self {
            Entry::Ready(task) => Some((Activity::Running, task)),
            Entry::Waiting(task, _) | Entry::Blocked(task, _) => Some((Activity::Sleeping, task)),
            Entry::Suspended(task) => Some((Activity::Uninterruptible, task)),
            Entry::Ended { .. } => None,
        }
    }

    /// 終わっていないプロセス。
    pub(super) const fn task(&mut self) -> Option<&mut Task<C>> {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => Some(task),
            Entry::Ended { .. } => None,
        }
    }

    /// このプロセスのスレッド。終わって受け取られていないものも持つ。
    pub(super) const fn thread(&self) -> &Thread {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => &task.own,
            Entry::Ended { own, .. } => own,
        }
    }

    /// nice 値の判断に要るもの。
    pub(super) const fn holder(&self) -> Holder {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => task.process.holder(&task.own),
            Entry::Ended { own, process, .. } => process.holder(own),
        }
    }

    /// グループの判断に要る、番号の組。
    pub(super) const fn member(&self) -> Member {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => task.process.member(),
            Entry::Ended { process, .. } => process.member(),
        }
    }

    /// ジョブ制御で止まっていれば、止めたシグナル。
    pub(super) const fn halted(&self) -> Option<Signal> {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => task.process.job.halted(),
            Entry::Ended { .. } => None,
        }
    }

    /// 終わっていないプロセスのシグナルの設定。
    pub(super) const fn signals(&mut self) -> Option<(&mut ProcessSignals, &mut Signals)> {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => Some((&mut task.process.handlers, &mut task.signals)),
            Entry::Ended { .. } => None,
        }
    }
}

/// 利用者 `user` のプロセスなら、残っているシグナルの数。
const fn queued_of(own: &Thread, state: &ProcessState, signals: &Signals, user: u32) -> usize {
    if own.user() == user { signals.queued(&state.handlers) } else { 0 }
}

/// 番号ごとのプロセス。順番の来ているプロセスは、進める間は表から外れる。
pub(super) struct Table<C>(BTreeMap<u32, Entry<C>>);

impl<C> Deref for Table<C> {
    type Target = BTreeMap<u32, Entry<C>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<C> DerefMut for Table<C> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<C> Table<C> {
    /// 番号 `first` の実行待ちのプロセス `task` だけの表。
    pub(super) fn of(first: u32, task: Task<C>) -> Table<C> {
        Table(BTreeMap::from([(first, Entry::Ready(task))]))
    }

    /// 全てのプロセスの、nice 値の判断に要るものを `holders` に足す。
    pub(super) fn hold(&self, holders: &mut Vec<Holder>) {
        for entry in self.0.values() {
            holders.push(entry.holder());
        }
    }

    /// 終わっていないプロセスの、グループの判断に要るものを `members` に足す。
    pub(super) fn living_members(&self, members: &mut Vec<Member>) {
        for entry in self.0.values() {
            if !matches!(entry, Entry::Ended { .. }) {
                members.push(entry.member());
            }
        }
    }

    /// まだ終わっていないプロセスの番号の一つ。
    pub(super) fn alive(&self) -> Option<u32> {
        for (pid, entry) in &self.0 {
            if !matches!(entry, Entry::Ended { .. }) {
                return Some(*pid);
            }
        }
        None
    }

    /// 番号 `pid` のプロセスの子のうち、`wanted` が指すものの番号と、知らせることのある様子。
    pub(super) fn children(&self, pid: u32, own_group: u32, wanted: Await) -> impl Iterator<Item = (u32, bool)> {
        self.0.iter().filter_map(move |(child, entry)| {
            // (受け取れるかは、終わったか、頼む変化があるか)
            let (member, ended, changed) = match entry {
                Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => (task.process.member(), false, task.process.job.unreported(wanted.stops, wanted.continues).is_some()),
                Entry::Ended { process, .. } => (process.member(), true, false),
            };
            // (終わった子を知らせない頼みには、終わった子は当たらない)
            let shown = !ended || wanted.information.is_none_or(|information| information.exited);
            let chosen = wanted.child.covers(&member, pid, own_group) && !wanted.cloned_only && shown;
            chosen.then_some((*child, ended || changed))
        })
    }

    /// 途中で待っている呼び出しが、待っているもの。止められたプロセスの呼び出しは数えない。
    ///
    /// # 契約
    /// - 後: 全ての待っている呼び出しから決めた、待つもの @test(processes_behave_like_linux)
    pub(super) fn awaited(&self) -> Idle<Instant> {
        let calls = self.0.values().filter_map(|entry| match entry {
            Entry::Blocked(task, pending) if task.process.job.halted().is_none() => Some((pending.waits.until, pending.waits.input)),
            Entry::Blocked(..) | Entry::Ready(_) | Entry::Waiting(..) | Entry::Suspended(_) | Entry::Ended { .. } => None,
        });
        // (タイマーは、呼び出しが何を待っていても鳴る時刻に起こす)
        let timers = self.0.values().filter_map(|entry| match entry {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => task.process.timer.deadline().map(|at| (Some(Instant::from_nanos(at)), false)),
            Entry::Ended { .. } => None,
        });
        schedule::idle::<Instant>(calls.chain(timers))
    }

    /// 途中で待つ呼び出しがあるか。
    pub(super) fn blocked(&self) -> bool {
        self.0.values().any(|entry| matches!(entry, Entry::Blocked(task, _) if task.process.job.halted().is_none()))
    }
}
