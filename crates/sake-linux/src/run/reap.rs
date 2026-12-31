//! 子を待ち、終わりと停止を親へ知らせる。

use sake_linux_core::userns::Global;
use super::table;
use super::ringing;
use sake_files::store::Store;
use sake_cpu::alu::low32;
use crate::calls::Await;
use crate::disk::Disk;
use crate::groups::{self, Member};
use sake_linux_core::jobcontrol;
use sake_linux_core::waiting::{self, Found};
use sake_linux_core::schedule::{self, Reap};
use crate::thread::Living;
use crate::end::{End, Signal, state};
use crate::machine::Machine;
use crate::errno::Errno;
use crate::signals::{Cause, Queue, Sent};
use super::options::Memories;
use crate::run::table::{Run, Slot, Task, Zombie};
use super::{SIGNAL_INFORMATION, Processes, hear, exit, failure, broken};

impl<M: Machine> Processes<M> {
    /// 番号 `pid` (グループ `own_group`) のプロセスの、`wanted` への今の答え。
    pub(super) fn reap(&self, pid: u32, own_group: u32, wanted: Await) -> Reap {
        schedule::reap(self.tasks.children(pid, own_group, wanted).into_iter(), wanted.at_once)
    }

    /// `wanted` の答えが決まれば、終わった子を一つ受け取って答える。まだ待つなら `None`。
    ///
    /// # 契約
    /// - 後: 終わった子があれば、番号の小さい子を除いて終わり方を書き、番号。当たる子が無ければ ECHILD、待たない頼みなら 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, disk, task — 子を除いた後で止まる
    pub(super) fn collect<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, wanted: Await) -> Result<Option<u64>, End> {
        let Member { process: pid, group: own, .. } = task.process.member();
        let child = match self.reap(pid, own, wanted) {
            Reap::Take(child) => child,
            Reap::NoChild => return Self::unanswered(memories, task, wanted, failure(Errno::NoChild)).map(Some),
            Reap::Nothing => return Self::unanswered(memories, task, wanted, 0).map(Some),
            Reap::Wait => return Ok(None),
        };
        let kept = wanted.information.is_some_and(|information| information.kept);
        let (word, (code, status), user, usage) = match self.tasks.get(child) {
            Some(Slot::Zombie(zombie)) => {
                let waited = (exit(&zombie.end)?.word(), exit(&zombie.end)?.child(), zombie.process.identity(&zombie.own).user, zombie.process.account.whole());
                // (残す頼みなら、子はそのままで、使った量も足さない)
                if !kept {
                    self.tasks.remove(child);
                    task.process.account.children = task.process.account.children.joined(waited.3);
                    disk.forget(child).map_err(broken)?;
                }
                waited
            }
            Some(Slot::Live(_) | Slot::Lent(_)) => {
                let waited = self.tasks.waited(child, wanted, kept).ok_or(state("知らせる変化が無い"))?;
                (waited.change.word(), waited.change.child(), waited.user, waited.usage)
            }
            None => return Err(state("知らせる子が無い")),
        };
        if wanted.status_at != 0 {
            let mut memory = memories.of(task.placed.process)?;
            if memory.copy_out(wanted.status_at, &word.to_le_bytes())? < 4 {
                return Ok(Some(failure(Errno::BadAddress)));
            }
        }
        if wanted.usage_at != 0 {
            let bytes = usage.rusage(M::ABI);
            let mut memory = memories.of(task.placed.process)?;
            if memory.copy_out(wanted.usage_at, &bytes)? < bytes.len() {
                return Ok(Some(failure(Errno::BadAddress)));
            }
        }
        let Some(information) = wanted.information else { return Ok(Some(child.into())) };
        let found = Found { code, process: child, user: disk.users.view(task.process.number()).users.seen(user), status };
        Ok(Some(if Self::informed(memories, task, information.at, Some(found))? { 0 } else { failure(Errno::BadAddress) }))
    }

    /// 知らせる子の無い答え `value`。`waitid` は `siginfo` に 0 を書く。
    pub(super) fn unanswered(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, wanted: Await, value: u64) -> Result<u64, End> {
        let written = match wanted.information {
            Some(information) => Self::informed(memories, task, information.at, None)?,
            None => true,
        };
        Ok(if written { value } else { failure(Errno::BadAddress) })
    }

    /// `waitid` の知らせを `at` に書く。`at` が 0 なら書かない。書けなければ偽。
    pub(super) fn informed(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, at: u64, found: Option<Found>) -> Result<bool, End> {
        if at == 0 {
            return Ok(true);
        }
        if !M::ABI.reaches(at, SIGNAL_INFORMATION) {
            return Ok(false);
        }
        let mut memory = memories.of(task.placed.process)?;
        for (offset, value) in waiting::information(M::ABI.word() == 8, found) {
            if memory.copy_out(at.saturating_add(offset), &value.to_le_bytes())? < 4 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// 終わったプロセス `task` (番号 `pid`) の使っていたものを放し、子と親へ知らせる。
    ///
    /// # 契約
    /// - 後: 子は番号 1 の子になり、親に SIGCHLD を送る。親が待つなら終わり方が残る @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, disk — 途中まで放して止まる (実行は終わる)
    pub(super) fn over<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, disk: &mut Disk<S>, pid: u32, mut task: Task<M::Cpu>, (end, now): (End, u64)) -> Result<(), End> {
        let leader = self.dismiss(memories, &mut task)?;
        // (先に終わったか、ここで終わらせた長のスレッドが、受け取られるまで残る)
        let own = match (leader, task.process.departed) {
            (Some(own), _) | (None, Some(own)) => own,
            (None, None) => task.own,
        };
        self.tasks.remove(pid);
        // (終わるプロセスのセマフォの操作を戻す)
        self.ipc.semaphores.exit(pid, now);
        let attached = self.attached_groups(Some(task.process.member()));
        // (終わるセッションの長は、制御端末を手放す)
        if pid == task.process.member().session {
            disk.files.disband_terminal(sake_files::Ending::Exited);
        }
        let alive = self.tasks.alive();
        if let Some(next) = alive {
            disk.files.exit(sake_files::Process(next)).map_err(broken)?;
            self.notify.settle(&mut disk.files);
        }
        self.orphan(disk, pid)?;
        self.hang_up(&attached);
        self.deliver_raised(None, disk);
        if pid == self.first {
            self.ended = Some(end);
            return Ok(());
        }
        let identity = task.process.identity(&own);
        let parent = identity.parent;
        let kept = match self.tasks.leader(parent) {
            Some(leader) => {
                let table::Held { state: held, entry: other } = self.tasks.thread_mut(leader).ok_or(state("スレッドの無いプロセス"))?;
                let (code, value) = exit(&end)?.child();
                let ticks = low32(task.process.account.own.ticks());
                // (SIGCHLD の既定は無視なので、送って終わることは無い)
                match other.strand.signals.send(&mut held.handlers, Signal::CHILD, Cause::Child { code, process: pid, user: identity.user, status: value, ticks }, Queue::Process) {
                    Sent::Ends | Sent::Passed | Sent::Full => {}
                }
                held.handlers.keeps_children()
            }
            // (終わって受け取られていない親には、知らせない)
            None => false,
        };
        if kept {
            self.tasks.insert(pid, Slot::Zombie(Zombie { own, process: task.process, signals: task.signals, end }));
        } else if alive.is_some() {
            disk.forget(pid).map_err(broken)?;
        }
        Ok(())
    }

    /// プロセス `process` が止まるか続いたことを、親に SIGCHLD で知らせる。`caller` は表から外れている呼んだプロセス。
    pub(super) fn tell_parent(&mut self, caller: Option<&mut Task<M::Cpu>>, process: u32, change: jobcontrol::Change) {
        let Some(leader) = self.tasks.leader(process) else { return };
        let Some((held, child)) = self.tasks.thread(leader) else { return };
        let (identity, ticks) = (held.identity(&child.strand.own), low32(held.account.own.ticks()));
        self.notify(caller, identity, ticks, change);
    }

    /// 番号と利用者が `child` の子の変化 `change` を、その親に知らせる。
    pub(super) fn notify(&mut self, caller: Option<&mut Task<M::Cpu>>, child: Living, ticks: u32, change: jobcontrol::Change) {
        let (code, status) = change.child();
        let cause = Cause::Child { code, process: child.process, user: child.user, status, ticks };
        if let Some(task) = caller
            && task.process.number() == child.parent
        {
            hear(&mut task.process.handlers, &mut task.signals, cause);
        } else if let Some(leader) = self.tasks.leader(child.parent)
            && let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(leader)
        {
            hear(&mut held.handlers, &mut entry.strand.signals, cause);
        }
    }

    /// 表から外れているスレッド `task` のプロセスを `signal` で止めて、表へ戻し、親に知らせる。
    pub(super) fn halt(&mut self, mut task: Task<M::Cpu>, signal: Signal) {
        let stopped = task.process.job.stop(signal);
        let (identity, ticks) = (task.process.identity(&task.own), low32(task.process.account.own.ticks()));
        self.tasks.put(task, Run::Ready);
        if stopped {
            self.notify(None, identity, ticks, jobcontrol::Change::Stopped(signal));
        }
    }

    /// 時刻の来たタイマーを鳴らして、シグナルを残す。残せば真。
    pub(super) fn ring(&mut self, thread: u32, now: u64) -> Result<bool, End> {
        let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(thread) else { return Ok(false) };
        let suspended = entry.run == Run::Suspended;
        ringing::ring(held, &mut entry.strand.signals, suspended, (thread, now))
    }

    /// 呼び出しを待つスレッド `thread` に止めるシグナルが次に届くなら、呼び出しを中断せずに止める。続けば、呼び出しは続きから。止めたか。
    pub(super) fn stop_sleeper(&mut self, thread: u32) -> bool {
        let Some((held, entry)) = self.tasks.thread(thread) else { return false };
        if !matches!(entry.run, Run::Waiting(_) | Run::Blocked(_)) || held.job.halted().is_some() {
            return false;
        }
        let member = held.member();
        let Some(signal) = self.tasks.take_stop(thread) else { return false };
        if signal != Signal::STOP && groups::orphaned(&self.members_alive(None), member.group) {
            return false;
        }
        let Some(job) = self.tasks.job(member.process) else { return false };
        job.stop(signal);
        self.tell_parent(None, member.process, jobcontrol::Change::Stopped(signal));
        true
    }

    /// 端末の止めるシグナル (SIGSTOP の他) は、親の居ないグループでは捨てる。
    pub(super) fn discards_stop(&self, task: &Task<M::Cpu>, signal: Signal) -> bool {
        signal != Signal::STOP && groups::orphaned(&self.members_alive(Some(task.process.member())), task.process.member().group)
    }

    /// 終わっていないプロセスと、実行の外の親。`extra` は表から外れているプロセス。
    pub(super) fn members_alive(&self, extra: Option<Member>) -> Vec<Member> {
        let mut members = Vec::new();
        self.tasks.living_members(&mut members);
        members.extend(extra);
        members.push(self.outer);
        members
    }

    /// 親の居るグループの番号。`extra` は表から外れているプロセス。
    pub(super) fn attached_groups(&self, extra: Option<Member>) -> Vec<u32> {
        let members = self.members_alive(extra);
        let mut attached = Vec::new();
        for member in &members {
            if !groups::orphaned(&members, member.group) {
                attached.push(member.group);
            }
        }
        attached.sort_unstable();
        attached.dedup();
        attached
    }

    /// `attached` のグループのうち、親が居なくなって止まったプロセスのあるものに、SIGHUP と SIGCONT を送る。
    pub(super) fn hang_up(&mut self, attached: &[u32]) {
        let members = self.members_alive(None);
        for &group in attached {
            if !groups::orphaned(&members, group) {
                continue;
            }
            let mut inside = Vec::new();
            let mut halted = false;
            for member in &members {
                if member.group == group {
                    inside.push(member.process);
                    halted |= match self.tasks.get(member.process) {
                        Some(slot) => slot.state().is_some_and(|held| held.job.halted().is_some()),
                        None => false,
                    };
                }
            }
            if !halted {
                continue;
            }
            for process in inside {
                let Some(leader) = self.tasks.leader(process) else { continue };
                let Some(table::Held { state: held, entry: other }) = self.tasks.thread_mut(leader) else { continue };
                // (カーネルが送るので、送ったプロセスは 0)
                for signal in [Signal::HANG_UP, Signal::CONTINUE] {
                    match other.strand.signals.post(&mut held.handlers, signal, Cause::Sent { process: 0, user: Global::new(0) }, Queue::Process) {
                        Sent::Ends | Sent::Passed | Sent::Full => {}
                    }
                }
                held.job.resume();
            }
        }
    }

    /// 終わるプロセス `pid` の子は番号 1 の子になる。受け取られていない終わり方は捨てる。
    pub(super) fn orphan<S: Store>(&mut self, disk: &mut Disk<S>, pid: u32) -> Result<(), End> {
        for child in self.tasks.processes() {
            let ended = match self.tasks.get_mut(child) {
                Some(Slot::Live(process)) => {
                    if process.state.member().parent == pid {
                        process.state.adopted();
                    }
                    None
                }
                Some(Slot::Zombie(zombie)) => Some(zombie.process.member().parent),
                Some(Slot::Lent(_)) | None => None,
            };
            if ended == Some(pid) {
                self.tasks.remove(child);
                disk.forget(child).map_err(broken)?;
            }
        }
        Ok(())
    }
}
