//! プロセスの表: 番号ごとのプロセスの様子と、表を読むだけで決まる問い。

use sake_linux_core::jobcontrol::{Change, Job};
use sake_linux_core::priority::{Holder, Niceness};
use sake_linux_core::schedule::{self, Idle};
use sake_ordered::BTreeMap;

use kome::{Instant, ProcessId, ThreadId};
use sake_mem::guest::len64;

use crate::calls::{Await, Request};
use crate::end::{End, Signal};
use crate::groups::Member;
use crate::mman::Waits;
use crate::signals::Signals;
use crate::usage::Usage;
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

/// 一つのスレッドが、順番を待つ間も自分で持つもの。
pub(super) struct Strand<C> {
    pub(super) placed: Placed<C>,
    pub(super) own: Thread,
    pub(super) signals: Signals,
    pub(super) lease: Lease,
}

/// 順番の来ているスレッドと、そのプロセス。進める間は表から外れる。
pub(super) struct Task<C> {
    /// スレッドの番号。
    pub(super) thread: u32,
    pub(super) placed: Placed<C>,
    pub(super) own: Thread,
    /// プロセスが持つもの。
    pub(super) process: ProcessState,
    pub(super) signals: Signals,
    pub(super) lease: Lease,
    /// 同じプロセスの他のスレッド。
    pub(super) siblings: BTreeMap<u32, Entry<C>>,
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

/// `/proc` に出すのに読む、一つのスレッド。順番の来ているものも表にあるものも同じ形で読む。
pub(super) struct View<'a, C> {
    pub(super) process: &'a ProcessState,
    pub(super) own: &'a Thread,
    pub(super) signals: &'a Signals,
    pub(super) placed: &'a Placed<C>,
}

impl<C> Task<C> {
    /// このスレッドの様子。
    pub(super) const fn view(&self) -> View<'_, C> {
        View { process: &self.process, own: &self.own, signals: &self.signals, placed: &self.placed }
    }
}

/// スレッドが止まっている理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Run {
    /// 順番が来れば進める。
    Ready,
    /// 子の終わりを待っている。
    Waiting(Await),
    /// 他のスレッドが進むまで、システムコールが終わらない。
    Blocked(Pending),
    /// 子がメモリを手放すのを待っている (vfork)。
    Suspended,
}

/// 表にある一つのスレッド。
pub(super) struct Entry<C> {
    pub(super) strand: Strand<C>,
    pub(super) run: Run,
}

impl<C> Entry<C> {
    /// プロセス `process` のこのスレッドの様子。
    pub(super) const fn view<'a>(&'a self, process: &'a ProcessState) -> View<'a, C> {
        View { process, own: &self.strand.own, signals: &self.strand.signals, placed: &self.strand.placed }
    }

    /// `/proc/<番号>/stat` の進み具合。
    pub(super) const fn activity(&self) -> Activity {
        match self.run {
            Run::Ready => Activity::Running,
            Run::Waiting(_) | Run::Blocked(_) => Activity::Sleeping,
            Run::Suspended => Activity::Uninterruptible,
        }
    }
}

/// 終わっていないプロセス。
pub(super) struct Process<C> {
    pub(super) state: ProcessState,
    /// 番号ごとのスレッド。順番の来ているスレッドは入らない。
    pub(super) threads: BTreeMap<u32, Entry<C>>,
}

/// 終わって、親が受け取るのを待っているプロセス。
pub(super) struct Zombie {
    pub(super) own: Thread,
    pub(super) process: ProcessState,
    pub(super) signals: Signals,
    pub(super) end: End,
}

/// 表にあるスレッドと、そのプロセスを書き換える。
pub(super) struct Held<'a, C> {
    pub(super) state: &'a mut ProcessState,
    pub(super) entry: &'a mut Entry<C>,
}

/// 止まったか続いた子から受け取るもの。
pub(super) struct Waited {
    pub(super) change: Change,
    pub(super) user: u32,
    pub(super) usage: Usage,
}

/// プロセスの番号ごとの様子。
pub(super) enum Slot<C> {
    Live(Process<C>),
    Zombie(Zombie),
}

impl<C> Slot<C> {
    /// プロセスが持つもの。
    pub(super) const fn state(&self) -> &ProcessState {
        match self {
            Slot::Live(process) => &process.state,
            Slot::Zombie(zombie) => &zombie.process,
        }
    }

    /// プロセスが持つもの。
    pub(super) const fn state_mut(&mut self) -> &mut ProcessState {
        match self {
            Slot::Live(process) => &mut process.state,
            Slot::Zombie(zombie) => &mut zombie.process,
        }
    }
}

/// 利用者 `user` のスレッドなら、残っているシグナルの数。
const fn queued_of(own: &Thread, state: &ProcessState, signals: &Signals, user: u32) -> usize {
    if own.user() == user { signals.queued(&state.handlers) } else { 0 }
}

/// プロセスの表。順番の来ているプロセスは、進める間は表から外れる。
pub(super) struct Table<C>(BTreeMap<u32, Slot<C>>);

impl<C> Table<C> {
    /// 番号 `first` の実行待ちの、スレッドが一つのプロセス `task` だけの表。
    pub(super) fn of(first: u32, state: ProcessState, strand: Strand<C>) -> Table<C> {
        let threads = BTreeMap::from([(first, Entry { strand, run: Run::Ready })]);
        Table(BTreeMap::from([(first, Slot::Live(Process { state, threads }))]))
    }

    /// スレッド `thread` を持つ、終わっていないプロセスの番号。
    pub(super) fn process_of(&self, thread: u32) -> Option<u32> {
        for (pid, slot) in &self.0 {
            if let Slot::Live(process) = slot
                && process.threads.contains_key(&thread)
            {
                return Some(*pid);
            }
        }
        None
    }

    /// スレッド `thread`。
    pub(super) fn thread(&self, thread: u32) -> Option<(&ProcessState, &Entry<C>)> {
        match self.0.get(&self.process_of(thread)?) {
            Some(Slot::Live(process)) => Some((&process.state, process.threads.get(&thread)?)),
            Some(Slot::Zombie(_)) | None => None,
        }
    }

    /// スレッド `thread`。
    pub(super) fn thread_mut(&mut self, thread: u32) -> Option<Held<'_, C>> {
        let pid = self.process_of(thread)?;
        match self.0.get_mut(&pid) {
            Some(Slot::Live(process)) => match process.threads.get_mut(&thread) {
                Some(entry) => Some(Held { state: &mut process.state, entry }),
                None => None,
            },
            Some(Slot::Zombie(_)) | None => None,
        }
    }

    /// プロセス `pid` のジョブ制御の様子。
    pub(super) fn job(&mut self, pid: u32) -> Option<&mut Job> {
        match self.0.get_mut(&pid) {
            Some(Slot::Live(process)) => Some(&mut process.state.job),
            Some(Slot::Zombie(_)) | None => None,
        }
    }

    /// 呼び出しを待つスレッド `thread` に次に届くのが止めるシグナルなら、取り出して返す。
    pub(super) fn take_stop(&mut self, thread: u32) -> Option<Signal> {
        let Held { state, entry } = self.thread_mut(thread)?;
        entry.strand.signals.take_stop(&mut state.handlers)
    }

    /// 止まったか続いた子 `pid` の、頼まれた変化と、長のスレッドの利用者と使った量。`kept` でなければ知らせたことにする。知らせる変化が無ければ `None`。
    pub(super) fn waited(&mut self, pid: u32, wanted: Await, kept: bool) -> Option<Waited> {
        let leader = self.leader(pid)?;
        let (held, entry) = self.thread(leader)?;
        let change = held.job.unreported(wanted.stops, wanted.continues)?;
        let found = Waited { change, user: held.identity(&entry.strand.own).user, usage: held.account.whole() };
        if !kept {
            self.job(pid)?.reported();
        }
        Some(found)
    }

    /// プロセス `pid` の長のスレッドの番号 (長が先に終わっていれば、残りの一番小さい番号)。
    pub(super) fn leader(&self, pid: u32) -> Option<u32> {
        match self.0.get(&pid) {
            Some(Slot::Live(process)) => process.threads.keys().next().copied(),
            Some(Slot::Zombie(_)) | None => None,
        }
    }

    /// 順番の来たスレッド `thread` を、プロセスごと表から外す。
    pub(super) fn take(&mut self, thread: u32) -> Option<(Task<C>, Run)> {
        let pid = self.process_of(thread)?;
        match self.0.remove(&pid)? {
            Slot::Live(mut process) => {
                let Entry { strand, run } = process.threads.remove(&thread)?;
                let Strand { placed, own, signals, lease } = strand;
                Some((Task { thread, placed, own, process: process.state, signals, lease, siblings: process.threads }, run))
            }
            Slot::Zombie(zombie) => {
                self.0.insert(pid, Slot::Zombie(zombie));
                None
            }
        }
    }

    /// [`Table::take`] で外したスレッドを、止まっている理由 `run` と一緒に戻す。
    pub(super) fn put(&mut self, task: Task<C>, run: Run) {
        let Task { thread, placed, own, process, signals, lease, siblings } = task;
        let mut threads = siblings;
        threads.insert(thread, Entry { strand: Strand { placed, own, signals, lease }, run });
        self.0.insert(process.number(), Slot::Live(Process { state: process, threads }));
    }

    /// プロセス `pid` の様子。
    pub(super) fn get(&self, pid: u32) -> Option<&Slot<C>> {
        self.0.get(&pid)
    }

    /// プロセス `pid` の様子。
    pub(super) fn get_mut(&mut self, pid: u32) -> Option<&mut Slot<C>> {
        self.0.get_mut(&pid)
    }

    /// プロセス `pid` の様子を `slot` にする。
    pub(super) fn insert(&mut self, pid: u32, slot: Slot<C>) {
        self.0.insert(pid, slot);
    }

    /// プロセス `pid` を表から外す。
    pub(super) fn remove(&mut self, pid: u32) -> Option<Slot<C>> {
        self.0.remove(&pid)
    }

    /// 番号 `pid` のプロセスがあるか。
    pub(super) fn contains_key(&self, pid: u32) -> bool {
        self.0.contains_key(&pid)
    }

    /// プロセスの数。
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    /// プロセスの番号の並び。
    pub(super) fn processes(&self) -> Vec<u32> {
        let mut numbers = Vec::new();
        for pid in self.0.keys() {
            numbers.push(*pid);
        }
        numbers
    }

    /// スレッドの番号の並び (小さい順)。
    pub(super) fn threads(&self) -> Vec<u32> {
        let mut numbers = Vec::new();
        for slot in self.0.values() {
            if let Slot::Live(process) = slot {
                for thread in process.threads.keys() {
                    numbers.push(*thread);
                }
            }
        }
        numbers.sort_unstable();
        numbers
    }

    /// 全てのスレッドの、置いたもの。
    pub(super) fn placed(&self) -> Vec<ProcessId> {
        let mut spaces = Vec::new();
        for slot in self.0.values() {
            if let Slot::Live(process) = slot {
                for entry in process.threads.values() {
                    spaces.push(entry.strand.placed.process);
                }
            }
        }
        spaces
    }

    /// 全てのスレッドの、nice 値の判断に要るものを `holders` に足す。
    pub(super) fn hold(&self, holders: &mut Vec<Holder>) {
        for slot in self.0.values() {
            match slot {
                Slot::Live(process) => {
                    for entry in process.threads.values() {
                        holders.push(process.state.holder(&entry.strand.own));
                    }
                }
                Slot::Zombie(zombie) => holders.push(zombie.process.holder(&zombie.own)),
            }
        }
    }

    /// プロセス `pid` のスレッドの nice 値を `niceness` にする。
    pub(super) fn renice(&mut self, pid: u32, niceness: Niceness) {
        match self.0.get_mut(&pid) {
            Some(Slot::Live(process)) => {
                for entry in process.threads.values_mut() {
                    entry.strand.own.niceness = niceness;
                }
            }
            Some(Slot::Zombie(zombie)) => zombie.own.niceness = niceness,
            None => {}
        }
    }

    /// 全てのプロセス (終わって受け取られていないものも) の、グループの判断に要るものを `members` に足す。
    pub(super) fn all_members(&self, members: &mut Vec<Member>) {
        for slot in self.0.values() {
            members.push(slot.state().member());
        }
    }

    /// 終わっていないプロセスの、グループの判断に要るものを `members` に足す。
    pub(super) fn living_members(&self, members: &mut Vec<Member>) {
        for slot in self.0.values() {
            if let Slot::Live(process) = slot {
                members.push(process.state.member());
            }
        }
    }

    /// 利用者 `user` のスレッドに残っているシグナルの数。
    pub(super) fn queued_by(&self, user: u32) -> u64 {
        let mut queued = 0_u64;
        for slot in self.0.values() {
            match slot {
                Slot::Live(process) => {
                    for entry in process.threads.values() {
                        queued = queued.saturating_add(len64(queued_of(&entry.strand.own, &process.state, &entry.strand.signals, user)));
                    }
                }
                Slot::Zombie(zombie) => queued = queued.saturating_add(len64(queued_of(&zombie.own, &zombie.process, &zombie.signals, user))),
            }
        }
        queued
    }

    /// まだ終わっていないプロセスの番号の一つ。
    pub(super) fn alive(&self) -> Option<u32> {
        for (pid, slot) in &self.0 {
            if matches!(slot, Slot::Live(_)) {
                return Some(*pid);
            }
        }
        None
    }

    /// 止まり方 `wanted` に当たるスレッドの数。
    pub(super) fn count(&self, wanted: fn(Run, bool) -> bool) -> u64 {
        let mut count = 0_u64;
        for slot in self.0.values() {
            if let Slot::Live(process) = slot {
                let halted = process.state.job.halted().is_some();
                for entry in process.threads.values() {
                    if wanted(entry.run, halted) {
                        count = count.saturating_add(1);
                    }
                }
            }
        }
        count
    }

    /// ジョブ制御で止まっているプロセスがあれば、止めたシグナルの一つ。
    pub(super) fn halted(&self) -> Option<Signal> {
        for slot in self.0.values() {
            if let Slot::Live(process) = slot
                && let Some(signal) = process.state.job.halted()
            {
                return Some(signal);
            }
        }
        None
    }

    /// 途中で待っている呼び出しの一つ。
    pub(super) fn pending(&self) -> Option<Pending> {
        for slot in self.0.values() {
            if let Slot::Live(process) = slot {
                for entry in process.threads.values() {
                    if let Run::Blocked(pending) = entry.run {
                        return Some(pending);
                    }
                }
            }
        }
        None
    }

    /// 番号 `pid` のプロセスの子のうち、`wanted` が指すものの番号と、知らせることのある様子。
    pub(super) fn children(&self, pid: u32, own_group: u32, wanted: Await) -> Vec<(u32, bool)> {
        let mut children = Vec::new();
        for (child, slot) in &self.0 {
            // (受け取れるかは、終わったか、頼む変化があるか)
            let (member, ended, changed) = match slot {
                Slot::Live(process) => (process.state.member(), false, process.state.job.unreported(wanted.stops, wanted.continues).is_some()),
                Slot::Zombie(zombie) => (zombie.process.member(), true, false),
            };
            // (終わった子を知らせない頼みには、終わった子は当たらない)
            let shown = !ended || wanted.information.is_none_or(|information| information.exited);
            if wanted.child.covers(&member, pid, own_group) && !wanted.cloned_only && shown {
                children.push((*child, ended || changed));
            }
        }
        children
    }

    /// 途中で待っている呼び出しが、待っているもの。止められたプロセスの呼び出しは数えない。
    ///
    /// # 契約
    /// - 後: 全ての待っている呼び出しから決めた、待つもの @test(processes_behave_like_linux)
    pub(super) fn awaited(&self) -> Idle<Instant> {
        let mut waits = Vec::new();
        for slot in self.0.values() {
            if let Slot::Live(process) = slot {
                let halted = process.state.job.halted().is_some();
                for entry in process.threads.values() {
                    if let Run::Blocked(pending) = entry.run
                        && !halted
                    {
                        waits.push((pending.waits.until, pending.waits.input));
                    }
                }
                // (タイマーは、呼び出しが何を待っていても鳴る時刻に起こす)
                if let Some(at) = process.state.timer.deadline() {
                    waits.push((Some(Instant::from_nanos(at)), false));
                }
            }
        }
        schedule::idle::<Instant>(waits.into_iter())
    }

    /// 途中で待つ呼び出しがあるか。
    pub(super) fn blocked(&self) -> bool {
        self.count(|run, halted| matches!(run, Run::Blocked(_)) && !halted) > 0
    }
}
