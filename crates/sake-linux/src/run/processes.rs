//! 答えを返し、プロセスを作り、手放す。

use sake_linux_core::userns::table::Credentials;
use crate::disk::{Entry, Who};
use sake_linux_core::clone::Entering;
use sake_linux_core::userns::table::Fork;
use sake_linux_core::ipc::shm::Visit;
use crate::mman::Layout;
use super::table;
use sake_ordered::BTreeMap;
use sake_files::store::Store;
use crate::calls::{self, Kind, Sharing, Spawn};
use crate::disk::Disk;
use sake_linux_core::robust;
use crate::end::{End, state};
use crate::machine::Machine;
use crate::thread::Thread;
use super::options::{Memories, Step};
use super::dying::{Robust, wake_one};
use crate::run::table::{Lease, Leaving, Placed, Run, Slot, Strand, Task};
use super::{Processes, broken};

impl<M: Machine> Processes<M> {
    /// システムコールの答えを戻して、実行待ちにする。
    pub(super) fn answer(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, value: u64) -> Result<Step, End> {
        M::answer(&mut task.placed.cpu, value);
        M::returned(&mut task.placed.cpu);
        Self::resume(memories, task)
    }

    /// 処理を終えたスレッドを実行待ちへ戻す。
    pub(super) fn resume(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>) -> Result<Step, End> {
        memories.spaces.of(task.placed.process).resume(task.placed.thread)?;
        Ok(Step::Again)
    }

    /// `parent` から `spawn` の頼むプロセスかスレッドを作り、その番号を返す。
    ///
    /// # 契約
    /// - 拒む: 子の局所の場所を置けなければ、何も作らずに `Failure`。資源の上限と kome の失敗なら `End`
    /// - 後: 子のプロセスは親のメモリ (写すなら、分け合う所の他は写し)・記述子・シグナルの設定で、スレッドは親のプロセスのまま、0 の答えから続ける @test(processes_behave_like_linux) @test(threads_behave_like_linux)
    /// - 失敗: 変えうる self, disk, parent — 途中まで作って止まる (実行は終わる)
    pub(super) fn spawn<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, parent: &mut Task<M::Cpu>, disk: &mut Disk<S>, spawn: Spawn, now: u64) -> Result<Result<u32, crate::mman::Failure>, End> {
        if !self.admits(parent) {
            return Ok(Err(crate::mman::Failure::Errno(crate::errno::Errno::Again)));
        }
        if let Err(refused) = self.room_for(parent.thread, spawn.kind) {
            return Ok(Err(crate::mman::Failure::Errno(refused)));
        }
        let mut cpu = parent.placed.cpu.clone();
        M::answer(&mut cpu, 0);
        M::returned(&mut cpu);
        // (子はハードウェアのブレークポイントと監視点を持たない)
        if let Some(debuggee) = M::debuggee(&mut cpu) {
            debuggee.forget_hardware();
        }
        if spawn.stack != 0 {
            M::set_pointer(&mut cpu, spawn.stack)?;
        }
        if let Some(value) = spawn.thread_local {
            let mut memory = memories.of(parent.placed.process)?;
            if let Err(refused) = M::set_thread_local(&mut cpu, &mut memory, value) {
                return Ok(Err(refused));
            }
        }
        let mut pid = self.next;
        while self.tasks.contains_key(pid) || self.tasks.process_of(pid).is_some() || pid == parent.thread {
            pid = pid.checked_add(1).ok_or(state("プロセスの番号が尽きた"))?;
        }
        self.next = pid.checked_add(1).ok_or(state("プロセスの番号が尽きた"))?;
        self.spawned = self.spawned.saturating_add(1);
        // (番号は、書き込むメモリを写す前に振る)
        let born = Fork { parent: parent.thread, child: pid };
        match spawn.kind {
            Kind::Thread => self.pids.spawn_thread(born),
            Kind::Process { .. } => self.pids.fork(born),
        }
        let number = self.pids.view(parent.thread).shown(pid).number().to_le_bytes();
        let waiter = parent.thread;
        let mut memory = memories.of(parent.placed.process)?;
        // (番号を書けない番地でも、Linux は子を作る)
        if let Some(at) = spawn.parent_id_at {
            memory.copy_out(at, &number)?;
        }
        let (process, lease) = match spawn.kind {
            Kind::Thread | Kind::Process { sharing: Sharing::Borrow, .. } => {
                let lease = if spawn.kind == Kind::Thread { Lease::Own } else { Lease::Waited { parent: waiter } };
                (parent.placed.process, lease)
            }
            Kind::Process { sharing: sharing @ (Sharing::Copy | Sharing::CopyAndWait), .. } => {
                memory.fill_shared()?;
                let layout = memory.layout.clone();
                let process = memories.spaces.fork(parent.placed.process, M::ABI.width(), |at| layout.is_shared(at))?;
                memories.layouts.insert(process, layout.copied(self.serial()?));
                self.attach_copied(&layout, parent.process.number())?;
                let lease = if sharing == Sharing::Copy { Lease::Own } else { Lease::Waited { parent: waiter } };
                (process, lease)
            }
        };
        let thread = memories.spaces.of(process).thread()?;
        let placed = Placed { cpu, process, thread };
        let mut own = parent.own.forked(spawn.cleared_at);
        if let Some(at) = spawn.child_id_at {
            memories.of(process)?.copy_out(at, &self.pids.view(pid).shown(pid).number().to_le_bytes())?;
        }
        match spawn.kind {
            Kind::Thread => {
                // (同じメモリのスレッドには、届けたやり直せる区間は引き継がれない)
                own.unregister();
                let mut child = Strand { placed, own, signals: parent.signals.spawned(), lease };
                Self::adopt(&parent.own, spawn, &mut child, &mut parent.process.handlers);
                self.ipc.fork(Fork { parent: parent.thread, child: pid });
                disk.hosts.fork(Fork { parent: parent.thread, child: pid });
                disk.times.share(Fork { parent: parent.thread, child: pid });
                disk.cgroups.fork(Fork { parent: parent.thread, child: pid });
                let who = Who { process: parent.process.number(), thread: pid };
                disk.add_thread(who.process, pid).map_err(broken)?;
                self.enter_spawned(disk, who, &child, spawn.entering)?;
                self.tasks.join(parent.process.number(), pid, child);
            }
            Kind::Process { sharing, resets_handlers } => {
                if sharing == Sharing::Borrow {
                    own.unregister();
                }
                let mut state = parent.process.forked(pid);
                state.started = now;
                // (新しい PID の名前空間の番号 1 は、中からの既定の動作のシグナルを受けない)
                if self.pids.leads(pid).is_some() {
                    state.handlers.protect();
                }
                if resets_handlers {
                    state.handlers.reset();
                }
                let mut child = Strand { placed, own, signals: parent.signals.forked(), lease };
                Self::adopt(&parent.own, spawn, &mut child, &mut state.handlers);
                disk.fork(Who { process: parent.process.number(), thread: parent.thread }, pid, sharing).map_err(broken)?;
                self.ipc.fork(Fork { parent: parent.thread, child: pid });
                self.enter_spawned(disk, Who { process: pid, thread: pid }, &child, spawn.entering)?;
                disk.settle_ipc(pid, &self.ipc).map_err(broken)?;
                // (`clone3` で頼んだ新しい時刻の名前空間には、メモリを借りない子はすぐに入る)
                if spawn.entering.time && sharing != Sharing::Borrow {
                    disk.times.execute(pid);
                    disk.settle_time(pid).map_err(broken)?;
                }
                self.tasks.insert(pid, Slot::Live(Box::new(table::Process { state, threads: BTreeMap::from([(pid, table::Entry { strand: child, run: Run::Ready })]) })));
            }
        }
        Ok(Ok(pid))
    }

    /// 作ったスレッド `child` を、旗の頼む新しい名前空間に入れる。
    fn enter_spawned<S: Store>(&mut self, disk: &mut Disk<S>, who: Who, child: &Strand<M::Cpu>, entering: Entering) -> Result<(), End> {
        let ids = child.own.credentials();
        let own = Credentials { user: ids.user, group: ids.group };
        // (呼び出しの側で確かめた後なので、断られるのは内部の食い違い)
        disk.enter(who, own, entering, &mut self.ipc).map_err(unentered)
    }

    /// 番号 `number` の指すプロセス。`task` は表から外れている呼んだスレッド。
    pub(super) fn owner(&self, task: &Task<M::Cpu>, number: u32) -> Option<u32> {
        let own = task.process.number();
        if number == task.thread || self.tasks.sibling(own, number).is_some() {
            Some(own)
        } else if self.tasks.contains_key(number) {
            Some(number)
        } else {
            self.tasks.process_of(number)
        }
    }

    /// スレッドの使っていたメモリを手放す。待っている親があれば、進められるようにする。`leaving` のスレッドは表に無い。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 他に使うスレッドが無ければメモリは無くなる。あれば、覚えた番地に 0 を書いて待ち手を一つ起こし、区画の変化とともに残る @test(processes_behave_like_linux) @test(threads_behave_like_linux)
    /// - 失敗: 変えうる self, leaving — 途中まで放して止まる (実行は終わる)
    pub(super) fn release(&mut self, memories: &mut Memories<'_, M::Region>, leaving: Leaving<'_>) -> Result<(), End> {
        let Leaving { thread, process, space, running, own, lease, account } = leaving;
        let resident = memories.spaces.of(space).resident()?;
        account.own.peak = account.own.peak.max(resident);
        // (持ったままの robust futex は、メモリを手放す前に、持ち主が終わったと印す)
        let head = own.unguard();
        let owner = robust::Owner(self.pids.view(thread).shown(thread));
        if head != 0 {
            let mut list = Robust::<M> { memory: memories.of(space)?, space, futexes: &mut self.futexes, failed: None };
            robust::release(&mut list, M::ABI.longs(), head, owner);
            if let Some(end) = list.failed {
                return Err(end);
            }
        }
        let cleared_at = own.release();
        if self.tasks.placed().contains(&space) {
            let mut memory = memories.of(space)?;
            // (書けない番地でも、Linux は手放す)
            if cleared_at != 0 && memory.copy_out(cleared_at, &0_u32.to_le_bytes())? == 4 {
                let key = calls::shared_key(&memory, space, cleared_at);
                wake_one(&mut self.futexes, key);
            }
            memory.space.end_thread(running)?;
        } else {
            self.detach_segments(memories, space, process)?;
            memories.finish(space)?;
        }
        self.futexes.waiters.leave(thread);
        self.ipc.forget_waiting(thread);
        self.ipc.leave(thread);
        // (待っていた親は、終わっていることもある)
        if let Lease::Waited { parent } = std::mem::replace(lease, Lease::Own)
            && let Some((waiting, run)) = self.tasks.take(parent)
        {
            if run == Run::Suspended {
                // (追う側への知らせを残した親は、答えを戻すときに進める)
                if waiting.own.answering.is_none() {
                    Self::resume(memories, &waiting)?;
                }
                self.tasks.put(waiting, Run::Ready);
            } else {
                self.tasks.put(waiting, run);
            }
        }
        Ok(())
    }

    /// 呼んだスレッド `task` のメモリを手放してから、同じプロセスの他のスレッドを終わらせる。長のスレッドが残りに居れば、その持っていたものを返す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: プロセスのスレッドは表に無く、その使っていたメモリも無い @test(threads_behave_like_linux)
    /// - 失敗: 変えうる self, task — 途中まで放して止まる (実行は終わる)
    pub(super) fn dismiss(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>) -> Result<Option<Thread>, End> {
        let pid = task.process.number();
        // (呼んだスレッドを先に手放すので、残りのスレッドが使うメモリは、最後の一つが手放すまで残る)
        self.release(memories, task.leaving())?;
        let mut leader = None;
        for thread in self.tasks.siblings(pid) {
            let Some(mut entry) = self.tasks.remove_sibling(pid, thread) else { continue };
            if thread == pid {
                leader = Some(entry.strand.own.clone());
            }
            self.release(memories, entry.strand.leaving(thread, pid, &mut task.process.account))?;
        }
        Ok(leader)
    }

    /// 呼んだスレッド `task` が `end` で終わる。残りのスレッドが無ければ、プロセスが終わる。
    ///
    /// # 契約
    /// - 後: 残りがあれば、呼んだスレッドだけが無くなる。無ければ、長が先に終わっていても `end` でプロセスが終わる @test(threads_behave_like_linux)
    /// - 失敗: 変えうる self, disk — 途中まで放して止まる (実行は終わる)
    pub(super) fn left<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, disk: &mut Disk<S>, mut task: Task<M::Cpu>, (end, now): (End, u64)) -> Result<(), End> {
        let pid = task.process.number();
        if self.tasks.siblings(pid).is_empty() {
            return self.over(memories, disk, pid, task, (end, now));
        }
        if task.thread == pid {
            task.process.departed = Some(task.own.clone());
        }
        self.mourn(task.thread, &task.own, (pid, task.process.member().group), &end)?;
        disk.files.end_thread(task.thread).map_err(broken)?;
        // (長の所属は、`/proc/<番号>/ns` を見せ続けるので、プロセスの終わりまで残す)
        if task.thread != pid {
            disk.times.forget(task.thread);
            disk.cgroups.forget(task.thread);
        }
        self.release(memories, task.leaving())?;
        // (robust futex の持ち主の番号を訳すので、名前空間の所属はメモリを手放すまで残す)
        if task.thread != pid {
            self.pids.forget(task.thread);
        }
        self.tasks.rejoin(task.process);
        Ok(())
    }

    /// 写した子の、共有メモリの対応づけを数える (親の呼び出しで開く)。
    fn attach_copied(&mut self, layout: &Layout, parent: u32) -> Result<(), End> {
        let by = Visit { process: parent, time: self.seconds };
        // (写す元が持つので、組は消えない)
        if self.ipc.settle(&layout.opened_by_copy(), by).is_empty() { Ok(()) } else { Err(state("写した対応づけで共有メモリが消えた")) }
    }

    /// アドレス空間を手放す前に、そこの共有メモリの対応づけを閉じる。
    fn detach_segments(&mut self, memories: &mut Memories<'_, M::Region>, space: kome::ProcessId, process: u32) -> Result<(), End> {
        let by = Visit { process, time: self.seconds };
        let closed = memories.of(space)?.layout.closed_by_end();
        for backing in self.ipc.settle(&closed, by) {
            memories.spaces.of(space).close_sparse(sake_process::space::Object::Segment(backing.0))?;
        }
        Ok(())
    }
}

/// 作った子が名前空間に入れないことは、呼び出しの側で確かめた後なので内部の食い違い。
const fn unentered(entry: Entry) -> End {
    match entry {
        Entry::Refused(_) => state("名前空間に入れない"),
        Entry::Files(refused) => broken(refused),
    }
}
