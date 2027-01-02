//! 表の全体を数え、並べる。

use sake_linux_core::seccomp::Confinement;
use sake_linux_core::userns::Global;
use sake_linux_core::groups::Waiter;
use sake_linux_core::jobcontrol::Asked;
use sake_linux_core::priority::{Holder, Niceness};
use sake_linux_core::ioprio::IoPriority;
use sake_linux_core::schedule::{self, Idle};
use sake_ordered::BTreeMap;
use kome::{Instant, ProcessId};
use sake_mem::guest::len64;
use crate::calls::Await;
use crate::end::Signal;
use crate::groups::Member;
use super::{Pending, Run, Slot, private_of, queued_of, Table};

impl<C> Table<C> {
    /// プロセスの番号の並び。
    pub(in crate::run) fn processes(&self) -> Vec<u32> {
        let mut numbers = Vec::new();
        for pid in self.0.keys() {
            numbers.push(*pid);
        }
        numbers
    }

    /// スレッドの番号の並び (小さい順)。
    pub(in crate::run) fn threads(&self) -> Vec<u32> {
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
    pub(in crate::run) fn placed(&self) -> Vec<ProcessId> {
        let mut spaces = Vec::new();
        for slot in self.0.values() {
            for entry in slot.entries().into_iter().flat_map(BTreeMap::values) {
                spaces.push(entry.strand.placed.process);
            }
        }
        spaces
    }

    /// 全てのスレッドの、nice 値の判断に要るものを `holders` に足す。順番の来ているプロセスのスレッドは呼ぶ側が足す。
    pub(in crate::run) fn hold(&self, holders: &mut Vec<Holder>) {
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

    /// 番号 `thread` のスレッド (受け取られていないプロセスは、その番号) の nice 値と I/O の優先度。
    pub(in crate::run) fn standing(&mut self, thread: u32) -> Option<(&mut Niceness, &mut IoPriority)> {
        for (pid, slot) in &mut self.0 {
            let own = match slot {
                Slot::Live(process) => process.threads.get_mut(&thread).map(|entry| &mut entry.strand.own),
                Slot::Lent(threads) => threads.get_mut(&thread).map(|entry| &mut entry.strand.own),
                Slot::Zombie(zombie) => (*pid == thread).then_some(&mut zombie.own),
            };
            if let Some(own) = own {
                return Some((&mut own.niceness, &mut own.io));
            }
        }
        None
    }

    /// 番号 `listener` の通知の記述子の濾過を持つ、終わっていないスレッドがあるか。
    pub(in crate::run) fn holds_listener(&self, listener: u64) -> bool {
        self.0.values().filter_map(Slot::entries).flat_map(BTreeMap::values).any(|entry| matches!(&entry.strand.own.confinement, Confinement::Filtered(filters) if filters.holds(listener)))
    }

    /// 全てのプロセス (終わって受け取られていないものも) の、グループの判断に要るものを `members` に足す。
    pub(in crate::run) fn all_members(&self, members: &mut Vec<Member>) {
        for slot in self.0.values() {
            if let Some(state) = slot.state() {
                members.push(state.member());
            }
        }
    }

    /// 終わっていないプロセスの、グループの判断に要るものを `members` に足す。
    pub(in crate::run) fn living_members(&self, members: &mut Vec<Member>) {
        for slot in self.0.values() {
            if let Slot::Live(process) = slot {
                members.push(process.state.member());
            }
        }
    }

    /// 利用者 `user` のスレッドに残っているシグナルの数。順番の来ているプロセスの、プロセスの列は呼ぶ側が数える。
    pub(in crate::run) fn queued_by(&self, user: Global) -> u64 {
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

    /// 利用者 `user` のスレッドと、受け取られていないプロセスの数。順番の来ているスレッドは呼ぶ側が数える。
    pub(in crate::run) fn owned_by(&self, user: Global) -> u64 {
        let mut owned = 0_u64;
        for slot in self.0.values() {
            for entry in slot.entries().into_iter().flat_map(BTreeMap::values) {
                if entry.strand.own.user() == user {
                    owned = owned.saturating_add(1);
                }
            }
            if let Slot::Zombie(zombie) = slot
                && zombie.own.user() == user
            {
                owned = owned.saturating_add(1);
            }
        }
        owned
    }

    /// まだ終わっていないプロセスの番号の一つ。
    pub(in crate::run) fn alive(&self) -> Option<u32> {
        for (pid, slot) in &self.0 {
            if slot.entries().is_some_and(|threads| !threads.is_empty()) {
                return Some(*pid);
            }
        }
        None
    }

    /// 止まり方 `wanted` に当たるスレッドの数。
    pub(in crate::run) fn count(&self, wanted: impl Fn(Run, bool) -> bool) -> u64 {
        let mut count = 0_u64;
        for slot in self.0.values() {
            // (順番の来ているプロセスは、止まっていない)
            let halted = slot.state().is_some_and(|state| state.job.halted().is_some());
            if let Some(threads) = slot.entries() {
                for entry in threads.values() {
                    // (追われているスレッドは、グループの停止の中でも追う側が進める)
                    if wanted(entry.run, halted && entry.strand.own.trace.is_none()) {
                        count = count.saturating_add(1);
                    }
                }
            }
        }
        count
    }

    /// ジョブ制御で止まっているプロセスがあれば、止めたシグナルの一つ。
    pub(in crate::run) fn halted(&self) -> Option<Signal> {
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
    pub(in crate::run) fn pending(&self) -> Option<Pending> {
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

    /// 番号 `pid` (グループ `own_group`) のプロセスの子と追っている相手のうち、`wanted` が指すものの番号と、知らせることのある様子。
    pub(in crate::run) fn children(&self, pid: u32, own_group: u32, wanted: Await) -> Vec<(u32, bool)> {
        let waiter = Waiter { process: pid, group: own_group };
        // (終わった子を知らせない頼みには、終わった子は当たらない)
        let exits = wanted.information.is_none_or(|information| information.exited);
        let mut children = Vec::new();
        for (child, slot) in &self.0 {
            // (受け取れるかは、終わったか、頼む変化があるか)
            let found = match slot {
                Slot::Live(process) => {
                    let traced = process.tracee(pid);
                    let changed = process.state.job.unreported(Asked { stops: wanted.stops, continues: wanted.continues }).is_some() || traced.is_some_and(|tracee| tracee.unreported().is_some());
                    let cloned = !wanted.cloned_only || traced.is_some();
                    (wanted.child.covers(&process.state.member(), waiter) && cloned).then_some(changed)
                }
                Slot::Zombie(zombie) => {
                    let member = zombie.process.member();
                    let own = wanted.child.covers(&member, waiter) && !wanted.cloned_only;
                    match zombie.tracer {
                        // (追う側が受け取るまで、親には終わっていないように見える)
                        Some(tracer) if tracer != pid => own.then_some(false),
                        Some(_) => (exits && wanted.child.names(&member, waiter)).then_some(true),
                        None => (own && exits).then_some(true),
                    }
                }
                // (順番の来ているプロセスは、自分の子ではない)
                Slot::Lent(_) => None,
            };
            if let Some(changed) = found {
                children.push((*child, changed));
            }
        }
        // (子でないか、長でないスレッドの、追っている相手)
        for thread in self.tracees(pid) {
            let Some((held, entry)) = self.thread(thread) else { continue };
            let member = Member { process: thread, ..held.member() };
            if children.iter().any(|(child, _)| *child == thread) || !wanted.child.names(&member, waiter) {
                continue;
            }
            children.push((thread, entry.strand.own.trace.is_some_and(|tracee| tracee.unreported().is_some())));
        }
        children
    }

    /// 途中で待っている呼び出しが、待っているもの。止められたプロセスの呼び出しは数えない。
    ///
    /// # 契約
    /// - 後: 全ての待っている呼び出しから決めた、待つもの。`alarm` は記述子のタイマーの次の時刻で、呼び出しが何を待っていても起こす @test(processes_behave_like_linux)
    pub(in crate::run) fn awaited(&self, alarm: Option<Instant>) -> Idle<Instant> {
        let mut waits = Vec::new();
        if let Some(at) = alarm
            && self.blocked()
        {
            waits.push((Some(at), false));
        }
        for slot in self.0.values() {
            if let Slot::Live(process) = slot {
                let halted = process.state.job.halted().is_some();
                for entry in process.threads.values() {
                    if let Run::Blocked(pending) = entry.run
                        && !(halted && entry.strand.own.trace.is_none())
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
    pub(in crate::run) fn blocked(&self) -> bool {
        self.count(|run, halted| matches!(run, Run::Blocked(_)) && !halted) > 0
    }
}
