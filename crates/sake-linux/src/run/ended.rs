//! 終わったプロセスとスレッドを、親と追う側に知らせて受け取らせる。

use sake_linux_core::pidns::Shown;
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_linux_core::groups::Waiter;

use crate::calls::Await;
use crate::disk::Disk;
use crate::end::{End, Signal, state};
use crate::groups::Member;
use crate::machine::Machine;
use crate::signals::{Cause, Queue, Sent};
use super::table::{Held, Slot, Task, Waited, Zombie};
use super::{Processes, broken, exit};

impl<M: Machine> Processes<M> {
    /// 番号 `pid` (グループ `own_group`) の追う側が待つ、終わって受け取っていないスレッドのうち `wanted` が指すもの。
    pub(super) fn mourning(&self, pid: u32, own_group: u32, wanted: Await) -> Vec<(u32, bool)> {
        let waiter = Waiter { process: pid, group: own_group };
        let mut found = Vec::new();
        for mourned in &self.mourned {
            let member = Member { process: mourned.thread, parent: pid, group: mourned.group, session: 0, executed: false };
            if mourned.tracer == pid && wanted.information.is_none_or(|information| information.exited) && wanted.child.names(&member, waiter) {
                found.push((mourned.thread, true));
            }
        }
        found
    }

    /// 待つ答えの決まった `child` の様子を受け取る。`kept` なら残す。
    ///
    /// # 契約
    /// - 後: 終わったプロセスは、親でない追う側が受け取った後で親に知らせ、親が受け取れば無くなる @test(ptrace_behaves_like_linux) @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, disk, task — 子を除いた後で止まる
    pub(super) fn receive<S: Store>(&mut self, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, child: u32, kept: bool, wanted: Await) -> Result<Waited, End> {
        let pid = task.process.number();
        if let Some(index) = self.mourned.iter().position(|mourned| mourned.tracer == pid && mourned.thread == child) {
            let Some(mourned) = self.mourned.get(index) else { return Err(state("受け取る終わり方が無い")) };
            let waited = mourned.waited;
            if !kept {
                self.mourned.remove(index);
            }
            return Ok(waited);
        }
        let Some(Slot::Zombie(zombie)) = self.tasks.get(child) else { return self.tasks.waited(child, wanted, kept).ok_or(state("知らせる変化が無い")) };
        let status = exit(&zombie.end)?;
        let waited = Waited { word: status.word(), child: status.child(), user: zombie.process.identity(&zombie.own).user, usage: zombie.process.account.whole() };
        let tracing = zombie.tracer == Some(pid);
        // (残す頼みなら、子はそのままで、使った量も足さない)
        if kept {
            return Ok(waited);
        }
        let Some(Slot::Zombie(mut zombie)) = self.tasks.remove(child) else { return Err(state("受け取る子が無い")) };
        if tracing {
            zombie.tracer = None;
            self.report_ended(disk, child, *zombie)?;
        } else {
            task.process.account.children = task.process.account.children.joined(waited.usage);
            disk.files.forget(sake_files::Process(child)).map_err(broken)?;
        }
        Ok(waited)
    }

    /// 終わったプロセス `pid` を、親でない追う側 `tracer` が受け取るまで残し、SIGCHLD で知らせる。
    pub(super) fn await_tracer(&mut self, pid: u32, tracer: u32, zombie: Zombie) -> Result<(), End> {
        let cause = Self::child_cause(self.pids.view(tracer).shown(pid), &zombie)?;
        self.tasks.insert(pid, Slot::Zombie(Box::new(zombie)));
        self.tell_tracer(tracer, cause);
        Ok(())
    }

    /// 終わったプロセス `zombie` (番号 `pid`) の SIGCHLD の原因。
    fn child_cause(process: Shown, zombie: &Zombie) -> Result<Cause, End> {
        let (code, status) = exit(&zombie.end)?.child();
        let ticks = low32(zombie.process.account.own.ticks());
        Ok(Cause::Child { code, process, user: zombie.process.identity(&zombie.own).user, status, ticks })
    }

    /// 終わったプロセス `zombie` (番号 `pid`) を親に知らせる。親が待つなら終わり方を残す。
    pub(super) fn report_ended<S: Store>(&mut self, disk: &mut Disk<S>, pid: u32, zombie: Zombie) -> Result<(), End> {
        let parent = zombie.process.identity(&zombie.own).parent;
        let cause = Self::child_cause(self.pids.view(parent).shown(pid), &zombie)?;
        let kept = match self.tasks.leader(parent) {
            Some(leader) => {
                let Held { state: held, entry } = self.tasks.thread_mut(leader).ok_or(state("スレッドの無いプロセス"))?;
                // (SIGCHLD の既定は無視なので、送って終わることは無い)
                match entry.strand.signals.send(&mut held.handlers, Signal::CHILD, cause, Queue::Process) {
                    Sent::Ends | Sent::Passed | Sent::Full => {}
                }
                held.handlers.keeps_children()
            }
            // (終わって受け取られていない親には、知らせない)
            None => false,
        };
        if kept {
            self.tasks.insert(pid, Slot::Zombie(Box::new(zombie)));
        } else if self.tasks.alive().is_some() {
            disk.files.forget(sake_files::Process(pid)).map_err(broken)?;
        }
        Ok(())
    }

    /// 終わるプロセス `tracer` が受け取るはずだったプロセスを、親に知らせる。
    pub(super) fn release_zombies<S: Store>(&mut self, disk: &mut Disk<S>, tracer: u32) -> Result<(), End> {
        for pid in self.tasks.processes() {
            if !matches!(self.tasks.get(pid), Some(Slot::Zombie(zombie)) if zombie.tracer == Some(tracer)) {
                continue;
            }
            if let Some(Slot::Zombie(mut zombie)) = self.tasks.remove(pid) {
                zombie.tracer = None;
                self.report_ended(disk, pid, *zombie)?;
            }
        }
        Ok(())
    }
}
