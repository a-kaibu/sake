//! 一つの process と thread を引き、加え、外す。

use sake_linux_core::jobcontrol::{Asked, Job};
use sake_ordered::BTreeMap;
use sake_mem::guest::len64;
use crate::calls::Await;
use crate::end::Signal;
use crate::thread::ProcessState;
use super::{defer, Strand, Task, Run, Entry, Process, Held, Waited, Slot, Table};

impl<C> Table<C> {
    /// 番号 `first` の実行待ちの、スレッドが一つのプロセス `task` だけの表。
    pub(in crate::run) fn of(first: u32, state: ProcessState, strand: Strand<C>) -> Table<C> {
        let threads = BTreeMap::from([(first, Entry { strand, run: Run::Ready })]);
        Table(BTreeMap::from([(first, Slot::Live(Box::new(Process { state, threads })))]))
    }

    /// プロセス `pid` のスレッドの数。順番の来ているスレッドは呼ぶ側が足す。先に終わった長は数える。
    pub(in crate::run) fn population(&self, pid: u32) -> u64 {
        match self.0.get(&pid) {
            Some(Slot::Live(process)) => len64(process.threads.len()).saturating_add(u64::from(process.state.departed.is_some())),
            Some(Slot::Lent(threads)) => len64(threads.len()),
            Some(Slot::Zombie(_)) => 1,
            None => 0,
        }
    }

    /// スレッド `thread` を持つ、終わっていないプロセスの番号。順番の来ているスレッド自身は見つからない。
    pub(in crate::run) fn process_of(&self, thread: u32) -> Option<u32> {
        for (pid, slot) in &self.0 {
            if slot.entries().is_some_and(|threads| threads.contains_key(&thread)) {
                return Some(*pid);
            }
        }
        None
    }

    /// スレッド `thread`。
    pub(in crate::run) fn thread(&self, thread: u32) -> Option<(&ProcessState, &Entry<C>)> {
        match self.0.get(&self.process_of(thread)?) {
            Some(Slot::Live(process)) => Some((&process.state, process.threads.get(&thread)?)),
            Some(Slot::Lent(_) | Slot::Zombie(_)) | None => None,
        }
    }

    /// スレッド `thread`。
    pub(in crate::run) fn thread_mut(&mut self, thread: u32) -> Option<Held<'_, C>> {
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
    pub(in crate::run) fn job(&mut self, pid: u32) -> Option<&mut Job> {
        match self.0.get_mut(&pid) {
            Some(Slot::Live(process)) => Some(&mut process.state.job),
            Some(Slot::Lent(_) | Slot::Zombie(_)) | None => None,
        }
    }

    /// 呼び出しを待つスレッド `thread` に次に届くのが止めるシグナルなら、取り出して返す。
    pub(in crate::run) fn take_stop(&mut self, thread: u32) -> Option<Signal> {
        let Held { state, entry } = self.thread_mut(thread)?;
        entry.strand.signals.take_stop(&mut state.handlers)
    }

    /// 止まったか続いた子 `pid` の、頼まれた変化と、長のスレッドの利用者と使った量。`kept` でなければ知らせたことにする。知らせる変化が無ければ `None`。
    pub(in crate::run) fn waited(&mut self, pid: u32, wanted: Await, kept: bool) -> Option<Waited> {
        if let Some(found) = self.traced_stop(pid, kept) {
            return Some(found);
        }
        let leader = self.leader(pid)?;
        let (held, entry) = self.thread(leader)?;
        let change = held.job.unreported(Asked { stops: wanted.stops, continues: wanted.continues })?;
        let found = Waited { word: change.word(), child: change.child(), user: held.identity(&entry.strand.own).user, usage: held.account.whole() };
        if !kept {
            self.job(pid)?.reported();
        }
        Some(found)
    }

    /// プロセス `pid` の長のスレッドの番号 (長が先に終わっていれば、残りの一番小さい番号)。
    pub(in crate::run) fn leader(&self, pid: u32) -> Option<u32> {
        self.0.get(&pid)?.entries()?.keys().next().copied()
    }

    /// 順番の来たスレッド `thread` を、プロセスの持つものと一緒に表から外す。
    pub(in crate::run) fn take(&mut self, thread: u32) -> Option<(Task<C>, Run)> {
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
    pub(in crate::run) fn put(&mut self, task: Task<C>, run: Run) {
        let Task { thread, placed, own, process, signals, lease } = task;
        let pid = process.number();
        let mut threads = self.take_siblings(pid);
        threads.insert(thread, Entry { strand: Strand { placed, own, signals, lease }, run });
        self.0.insert(pid, Slot::Live(Box::new(Process { state: process, threads })));
    }

    /// 呼んだスレッドが終わり、残りのスレッドがあるプロセス `state` を表に戻す。
    pub(in crate::run) fn rejoin(&mut self, state: ProcessState) {
        let pid = state.number();
        let threads = self.take_siblings(pid);
        self.0.insert(pid, Slot::Live(Box::new(Process { state, threads })));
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
    pub(in crate::run) fn siblings(&self, pid: u32) -> Vec<u32> {
        let mut numbers = Vec::new();
        if let Some(Slot::Lent(threads)) = self.0.get(&pid) {
            for thread in threads.keys() {
                numbers.push(*thread);
            }
        }
        numbers
    }

    /// 順番の来ているスレッドと同じプロセス `pid` の、残りのスレッド `thread`。
    pub(in crate::run) fn sibling(&self, pid: u32, thread: u32) -> Option<&Entry<C>> {
        match self.0.get(&pid) {
            Some(Slot::Lent(threads)) => threads.get(&thread),
            Some(Slot::Live(_) | Slot::Zombie(_)) | None => None,
        }
    }

    /// [`Table::sibling`] を書き換える。
    pub(in crate::run) fn sibling_mut(&mut self, pid: u32, thread: u32) -> Option<&mut Entry<C>> {
        match self.0.get_mut(&pid) {
            Some(Slot::Lent(threads)) => threads.get_mut(&thread),
            Some(Slot::Live(_) | Slot::Zombie(_)) | None => None,
        }
    }

    /// [`Table::sibling`] を取り除く。
    pub(in crate::run) fn remove_sibling(&mut self, pid: u32, thread: u32) -> Option<Entry<C>> {
        match self.0.get_mut(&pid) {
            Some(Slot::Lent(threads)) => threads.remove(&thread),
            Some(Slot::Live(_) | Slot::Zombie(_)) | None => None,
        }
    }

    /// 順番の来ているスレッドのプロセス `pid` に、スレッド `thread` を足す。
    pub(in crate::run) fn join(&mut self, pid: u32, thread: u32, strand: Strand<C>) {
        if let Some(Slot::Lent(threads)) = self.0.get_mut(&pid) {
            threads.insert(thread, Entry { strand, run: Run::Ready });
        }
    }

    /// 表にあるスレッド `thread` が、長の止めていないシグナルを長に任せるようにする (長の設定が変わった後)。
    pub(in crate::run) fn defer(&mut self, thread: u32) {
        let Some(pid) = self.process_of(thread) else { return };
        let Some(Slot::Live(process)) = self.0.get_mut(&pid) else { return };
        let Some(mut entry) = process.threads.remove(&thread) else { return };
        defer(&process.threads, pid, thread, &mut entry.strand.signals);
        process.threads.insert(thread, entry);
    }

    /// プロセス `pid` の様子。
    pub(in crate::run) fn get(&self, pid: u32) -> Option<&Slot<C>> {
        self.0.get(&pid)
    }

    /// プロセス `pid` の様子。
    pub(in crate::run) fn get_mut(&mut self, pid: u32) -> Option<&mut Slot<C>> {
        self.0.get_mut(&pid)
    }

    /// プロセス `pid` の様子を `slot` にする。
    pub(in crate::run) fn insert(&mut self, pid: u32, slot: Slot<C>) {
        self.0.insert(pid, slot);
    }

    /// プロセス `pid` を表から外す。
    pub(in crate::run) fn remove(&mut self, pid: u32) -> Option<Slot<C>> {
        self.0.remove(&pid)
    }

    /// 番号 `pid` のプロセスがあるか。
    pub(in crate::run) fn contains_key(&self, pid: u32) -> bool {
        self.0.contains_key(&pid)
    }

    /// 表にあるスレッドと、受け取られていないプロセスの数。
    pub(in crate::run) fn len(&self) -> usize {
        let mut count = 0_usize;
        for slot in self.0.values() {
            count = count.saturating_add(match slot.entries() {
                Some(threads) => threads.len(),
                None => 1,
            });
        }
        count
    }
}
