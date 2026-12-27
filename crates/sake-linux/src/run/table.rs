//! プロセスの表: 番号ごとのプロセスの様子と、表を読むだけで決まる問い。

use sake_linux_core::groups::Waiter;
use sake_linux_core::jobcontrol::{Asked, Change, Job};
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
use crate::usage::{Account, Usage};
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
}

/// 親を止めて作ったプロセスが、メモリを手放すときに親へ返すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lease {
    /// 待っている親は無い。
    Own,
    /// 番号 `parent` のスレッドが待っている。
    Waited { parent: u32 },
}

/// メモリを手放すスレッドから、手放すのに要るもの。
pub(super) struct Leaving<'a> {
    /// スレッドの番号。
    pub(super) thread: u32,
    /// メモリのアドレス空間。
    pub(super) space: ProcessId,
    /// kome のスレッド。
    pub(super) running: ThreadId,
    pub(super) own: &'a mut Thread,
    pub(super) lease: &'a mut Lease,
    /// プロセスの帳簿。
    pub(super) account: &'a mut Account,
}

impl<C> Strand<C> {
    /// このスレッド `thread` がメモリを手放すのに要るもの。
    pub(super) const fn leaving<'a>(&'a mut self, thread: u32, account: &'a mut Account) -> Leaving<'a> {
        Leaving { thread, space: self.placed.process, running: self.placed.thread, own: &mut self.own, lease: &mut self.lease, account }
    }
}

/// `/proc` に出すのに読む、一つのスレッド。順番の来ているものも表にあるものも同じ形で読む。
pub(super) struct View<'a, C> {
    pub(super) process: &'a ProcessState,
    pub(super) own: &'a Thread,
    pub(super) signals: &'a Signals,
    pub(super) placed: &'a Placed<C>,
    /// プロセスのスレッドの数。
    pub(super) threads: u64,
}

impl<C> Task<C> {
    /// このスレッドの様子。`threads` はプロセスのスレッドの数。
    pub(super) const fn view(&self, threads: u64) -> View<'_, C> {
        View { process: &self.process, own: &self.own, signals: &self.signals, placed: &self.placed, threads }
    }

    /// このスレッドがメモリを手放すのに要るもの。
    pub(super) const fn leaving(&mut self) -> Leaving<'_> {
        Leaving { thread: self.thread, space: self.placed.process, running: self.placed.thread, own: &mut self.own, lease: &mut self.lease, account: &mut self.process.account }
    }

    /// このスレッドとプロセスの帳簿に、使った量 `used` を足す。
    pub(super) fn spend(&mut self, used: Usage) {
        self.process.account.own = self.process.account.own.joined(used);
        self.own.used = self.own.used.joined(used);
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
    /// スレッドが `threads` 個のプロセス `process` の、このスレッドの様子。
    pub(super) const fn view<'a>(&'a self, process: &'a ProcessState, threads: u64) -> View<'a, C> {
        View { process, own: &self.strand.own, signals: &self.strand.signals, placed: &self.strand.placed, threads }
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
    /// 番号ごとのスレッド。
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
    /// 順番の来ているスレッドが、プロセスの持つものと一緒に表の外にある。残りのスレッドはここに居る。
    Lent(BTreeMap<u32, Entry<C>>),
    Zombie(Zombie),
}

impl<C> Slot<C> {
    /// プロセスが持つもの。表の外にあれば `None`。
    pub(super) const fn state(&self) -> Option<&ProcessState> {
        match self {
            Slot::Live(process) => Some(&process.state),
            Slot::Zombie(zombie) => Some(&zombie.process),
            Slot::Lent(_) => None,
        }
    }

    /// プロセスが持つもの。表の外にあれば `None`。
    pub(super) const fn state_mut(&mut self) -> Option<&mut ProcessState> {
        match self {
            Slot::Live(process) => Some(&mut process.state),
            Slot::Zombie(zombie) => Some(&mut zombie.process),
            Slot::Lent(_) => None,
        }
    }

    /// 表にあるスレッド。
    const fn entries(&self) -> Option<&BTreeMap<u32, Entry<C>>> {
        match self {
            Slot::Live(process) => Some(&process.threads),
            Slot::Lent(threads) => Some(threads),
            Slot::Zombie(_) => None,
        }
    }
}

/// 番号 `pid` のプロセスの番号 `thread` のスレッドが、長の止めていないシグナルを長に任せる。長が子を待って止まっていれば任せない。
fn defer<C>(threads: &BTreeMap<u32, Entry<C>>, pid: u32, thread: u32, signals: &mut Signals) {
    let leader = match threads.get(&pid) {
        Some(leader) if thread != pid && leader.run != Run::Suspended => Some(&leader.strand.signals),
        Some(_) | None => None,
    };
    signals.defer(leader);
}

/// 利用者 `user` のスレッドなら、そのスレッドだけに残っているシグナルの数。
const fn private_of(own: &Thread, signals: &Signals, user: u32) -> usize {
    if own.user() == user { signals.private() } else { 0 }
}

/// 利用者 `user` のスレッドなら、残っているシグナルの数。
const fn queued_of(own: &Thread, state: &ProcessState, signals: &Signals, user: u32) -> usize {
    if own.user() == user { signals.queued(&state.handlers) } else { 0 }
}

/// プロセスの表。順番の来ているスレッドは、進める間は表から外れる。
pub(super) struct Table<C>(BTreeMap<u32, Slot<C>>);

impl<C> Table<C> {
    /// 番号 `first` の実行待ちの、スレッドが一つのプロセス `task` だけの表。
    pub(super) fn of(first: u32, state: ProcessState, strand: Strand<C>) -> Table<C> {
        let threads = BTreeMap::from([(first, Entry { strand, run: Run::Ready })]);
        Table(BTreeMap::from([(first, Slot::Live(Process { state, threads }))]))
    }

    /// プロセス `pid` のスレッドの数。順番の来ているスレッドは呼ぶ側が足す。先に終わった長は数える。
    pub(super) fn population(&self, pid: u32) -> u64 {
        match self.0.get(&pid) {
            Some(Slot::Live(process)) => len64(process.threads.len()).saturating_add(u64::from(process.state.departed.is_some())),
            Some(Slot::Lent(threads)) => len64(threads.len()),
            Some(Slot::Zombie(_)) => 1,
            None => 0,
        }
    }

    /// スレッド `thread` を持つ、終わっていないプロセスの番号。順番の来ているスレッド自身は見つからない。
    pub(super) fn process_of(&self, thread: u32) -> Option<u32> {
        for (pid, slot) in &self.0 {
            if slot.entries().is_some_and(|threads| threads.contains_key(&thread)) {
                return Some(*pid);
            }
        }
        None
    }

    /// スレッド `thread`。
    pub(super) fn thread(&self, thread: u32) -> Option<(&ProcessState, &Entry<C>)> {
        match self.0.get(&self.process_of(thread)?) {
            Some(Slot::Live(process)) => Some((&process.state, process.threads.get(&thread)?)),
            Some(Slot::Lent(_) | Slot::Zombie(_)) | None => None,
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
            Some(Slot::Lent(_) | Slot::Zombie(_)) | None => None,
        }
    }

    /// プロセス `pid` のジョブ制御の様子。
    pub(super) fn job(&mut self, pid: u32) -> Option<&mut Job> {
        match self.0.get_mut(&pid) {
            Some(Slot::Live(process)) => Some(&mut process.state.job),
            Some(Slot::Lent(_) | Slot::Zombie(_)) | None => None,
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
        let change = held.job.unreported(Asked { stops: wanted.stops, continues: wanted.continues })?;
        let found = Waited { change, user: held.identity(&entry.strand.own).user, usage: held.account.whole() };
        if !kept {
            self.job(pid)?.reported();
        }
        Some(found)
    }

    /// プロセス `pid` の長のスレッドの番号 (長が先に終わっていれば、残りの一番小さい番号)。
    pub(super) fn leader(&self, pid: u32) -> Option<u32> {
        self.0.get(&pid)?.entries()?.keys().next().copied()
    }

    /// 順番の来たスレッド `thread` を、プロセスの持つものと一緒に表から外す。
    pub(super) fn take(&mut self, thread: u32) -> Option<(Task<C>, Run)> {
        let pid = self.process_of(thread)?;
        match self.0.remove(&pid)? {
            Slot::Live(mut process) => {
                let Entry { strand, run } = process.threads.remove(&thread)?;
                let Strand { placed, own, mut signals, lease } = strand;
                defer(&process.threads, pid, thread, &mut signals);
                self.0.insert(pid, Slot::Lent(process.threads));
                Some((Task { thread, placed, own, process: process.state, signals, lease }, run))
            }
            other @ (Slot::Lent(_) | Slot::Zombie(_)) => {
                self.0.insert(pid, other);
                None
            }
        }
    }

    /// [`Table::take`] で外したスレッドを、止まっている理由 `run` と一緒に戻す。
    pub(super) fn put(&mut self, task: Task<C>, run: Run) {
        let Task { thread, placed, own, process, signals, lease } = task;
        let pid = process.number();
        let mut threads = self.take_siblings(pid);
        threads.insert(thread, Entry { strand: Strand { placed, own, signals, lease }, run });
        self.0.insert(pid, Slot::Live(Process { state: process, threads }));
    }

    /// 呼んだスレッドが終わり、残りのスレッドがあるプロセス `state` を表に戻す。
    pub(super) fn rejoin(&mut self, state: ProcessState) {
        let pid = state.number();
        let threads = self.take_siblings(pid);
        self.0.insert(pid, Slot::Live(Process { state, threads }));
    }

    /// 表の外にプロセスの持つものがある、番号 `pid` のプロセスの残りのスレッドを取り出して、プロセスを表から外す。
    fn take_siblings(&mut self, pid: u32) -> BTreeMap<u32, Entry<C>> {
        match self.0.remove(&pid) {
            Some(Slot::Lent(threads)) => threads,
            Some(other @ (Slot::Live(_) | Slot::Zombie(_))) => {
                self.0.insert(pid, other);
                BTreeMap::new()
            }
            None => BTreeMap::new(),
        }
    }

    /// 順番の来ているスレッドと同じプロセス `pid` の、残りのスレッドの番号の並び。
    pub(super) fn siblings(&self, pid: u32) -> Vec<u32> {
        let mut numbers = Vec::new();
        if let Some(Slot::Lent(threads)) = self.0.get(&pid) {
            for thread in threads.keys() {
                numbers.push(*thread);
            }
        }
        numbers
    }

    /// 順番の来ているスレッドと同じプロセス `pid` の、残りのスレッド `thread`。
    pub(super) fn sibling(&self, pid: u32, thread: u32) -> Option<&Entry<C>> {
        match self.0.get(&pid) {
            Some(Slot::Lent(threads)) => threads.get(&thread),
            Some(Slot::Live(_) | Slot::Zombie(_)) | None => None,
        }
    }

    /// [`Table::sibling`] を書き換える。
    pub(super) fn sibling_mut(&mut self, pid: u32, thread: u32) -> Option<&mut Entry<C>> {
        match self.0.get_mut(&pid) {
            Some(Slot::Lent(threads)) => threads.get_mut(&thread),
            Some(Slot::Live(_) | Slot::Zombie(_)) | None => None,
        }
    }

    /// [`Table::sibling`] を取り除く。
    pub(super) fn remove_sibling(&mut self, pid: u32, thread: u32) -> Option<Entry<C>> {
        match self.0.get_mut(&pid) {
            Some(Slot::Lent(threads)) => threads.remove(&thread),
            Some(Slot::Live(_) | Slot::Zombie(_)) | None => None,
        }
    }

    /// 順番の来ているスレッドのプロセス `pid` に、スレッド `thread` を足す。
    pub(super) fn join(&mut self, pid: u32, thread: u32, strand: Strand<C>) {
        if let Some(Slot::Lent(threads)) = self.0.get_mut(&pid) {
            threads.insert(thread, Entry { strand, run: Run::Ready });
        }
    }

    /// 表にあるスレッド `thread` が、長の止めていないシグナルを長に任せるようにする (長の設定が変わった後)。
    pub(super) fn defer(&mut self, thread: u32) {
        let Some(pid) = self.process_of(thread) else { return };
        let Some(Slot::Live(process)) = self.0.get_mut(&pid) else { return };
        let Some(mut entry) = process.threads.remove(&thread) else { return };
        defer(&process.threads, pid, thread, &mut entry.strand.signals);
        process.threads.insert(thread, entry);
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

    /// 表にあるスレッドと、受け取られていないプロセスの数。
    pub(super) fn len(&self) -> usize {
        let mut count = 0_usize;
        for slot in self.0.values() {
            count = count.saturating_add(match slot.entries() {
                Some(threads) => threads.len(),
                None => 1,
            });
        }
        count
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
            for thread in slot.entries().into_iter().flat_map(BTreeMap::keys) {
                numbers.push(*thread);
            }
        }
        numbers.sort_unstable();
        numbers
    }

    /// 全てのスレッドの、置いたもの。
    pub(super) fn placed(&self) -> Vec<ProcessId> {
        let mut spaces = Vec::new();
        for slot in self.0.values() {
            for entry in slot.entries().into_iter().flat_map(BTreeMap::values) {
                spaces.push(entry.strand.placed.process);
            }
        }
        spaces
    }

    /// 全てのスレッドの、nice 値の判断に要るものを `holders` に足す。順番の来ているプロセスのスレッドは呼ぶ側が足す。
    pub(super) fn hold(&self, holders: &mut Vec<Holder>) {
        for slot in self.0.values() {
            match slot {
                Slot::Live(process) => {
                    for (thread, entry) in &process.threads {
                        holders.push(process.state.holder(*thread, &entry.strand.own));
                    }
                }
                Slot::Zombie(zombie) => holders.push(zombie.process.holder(zombie.process.number(), &zombie.own)),
                Slot::Lent(_) => {}
            }
        }
    }

    /// 番号 `thread` のスレッド (受け取られていないプロセスは、その番号) の nice 値を `niceness` にする。
    pub(super) fn renice(&mut self, thread: u32, niceness: Niceness) {
        for (pid, slot) in &mut self.0 {
            let own = match slot {
                Slot::Live(process) => process.threads.get_mut(&thread).map(|entry| &mut entry.strand.own),
                Slot::Lent(threads) => threads.get_mut(&thread).map(|entry| &mut entry.strand.own),
                Slot::Zombie(zombie) => (*pid == thread).then_some(&mut zombie.own),
            };
            if let Some(own) = own {
                own.niceness = niceness;
                return;
            }
        }
    }

    /// 全てのプロセス (終わって受け取られていないものも) の、グループの判断に要るものを `members` に足す。
    pub(super) fn all_members(&self, members: &mut Vec<Member>) {
        for slot in self.0.values() {
            if let Some(state) = slot.state() {
                members.push(state.member());
            }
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

    /// 利用者 `user` のスレッドに残っているシグナルの数。順番の来ているプロセスの、プロセスの列は呼ぶ側が数える。
    pub(super) fn queued_by(&self, user: u32) -> u64 {
        let mut queued = 0_u64;
        for slot in self.0.values() {
            for entry in slot.entries().into_iter().flat_map(BTreeMap::values) {
                queued = queued.saturating_add(len64(private_of(&entry.strand.own, &entry.strand.signals, user)));
            }
            match slot {
                Slot::Live(process) => {
                    if process.threads.values().next().is_some_and(|entry| entry.strand.own.user() == user) {
                        queued = queued.saturating_add(len64(process.state.handlers.waiting()));
                    }
                }
                Slot::Zombie(zombie) => queued = queued.saturating_add(len64(queued_of(&zombie.own, &zombie.process, &zombie.signals, user))),
                Slot::Lent(_) => {}
            }
        }
        queued
    }

    /// まだ終わっていないプロセスの番号の一つ。
    pub(super) fn alive(&self) -> Option<u32> {
        for (pid, slot) in &self.0 {
            if slot.entries().is_some_and(|threads| !threads.is_empty()) {
                return Some(*pid);
            }
        }
        None
    }

    /// 止まり方 `wanted` に当たるスレッドの数。
    pub(super) fn count(&self, wanted: fn(Run, bool) -> bool) -> u64 {
        let mut count = 0_u64;
        for slot in self.0.values() {
            // (順番の来ているプロセスは、止まっていない)
            let halted = slot.state().is_some_and(|state| state.job.halted().is_some());
            if let Some(threads) = slot.entries() {
                for entry in threads.values() {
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
                Slot::Live(process) => (process.state.member(), false, process.state.job.unreported(Asked { stops: wanted.stops, continues: wanted.continues }).is_some()),
                Slot::Zombie(zombie) => (zombie.process.member(), true, false),
                // (順番の来ているプロセスは、自分の子ではない)
                Slot::Lent(_) => continue,
            };
            // (終わった子を知らせない頼みには、終わった子は当たらない)
            let shown = !ended || wanted.information.is_none_or(|information| information.exited);
            if wanted.child.covers(&member, Waiter { process: pid, group: own_group }) && !wanted.cloned_only && shown {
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
