//! PID の名前空間の番号 1 の決まり: 番号 1 が終わると中の全部が終わり、親の居なくなった子は番号 1 が引き取り、終わった名前空間には何も生まれない。

use sake_files::store::Store;

use crate::calls::Kind;
use crate::disk::Disk;
use crate::end::{End, Signal};
use crate::errno::Errno;
use crate::machine::Machine;
use super::options::Memories;
use super::table::Slot;
use super::{Processes, broken};

impl<M: Machine> Processes<M> {
    /// スレッド `parent` が `kind` のものを作れるか。
    ///
    /// # 契約
    /// - 拒む: 番号 1 の終わった名前空間へのプロセスは ENOMEM、子の名前空間が居る所と違うスレッドは EINVAL
    pub(super) fn room_for(&self, parent: u32, kind: Kind) -> Result<(), Errno> {
        match kind {
            Kind::Thread => self.pids.may_spawn_thread(parent),
            Kind::Process { .. } => self.pids.may_fork(parent),
        }
    }

    /// 終わるプロセス `pid` が PID の名前空間の番号 1 なら、中の他のプロセスを SIGKILL で終わらせる。番号 1 の親が知るのは、中が空になった後。
    ///
    /// # 契約
    /// - 後: 中と子孫の名前空間のプロセスは終わっている
    /// - 失敗: 変えうる self, disk — 途中まで終わらせて止まる (実行は終わる)
    pub(super) fn close_namespace<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, disk: &mut Disk<S>, pid: u32, now: u64) -> Result<(), End> {
        if self.pids.leads(pid).is_none() {
            return Ok(());
        }
        for thread in self.pids.close(pid) {
            // (同じプロセスのスレッドは、プロセスを終わらせるときに一緒に終わる。表に無いものは、もう終わっている)
            if self.tasks.process_of(thread) == Some(pid) {
                continue;
            }
            let Some((task, _)) = self.tasks.take(thread) else { continue };
            let inside = task.process.number();
            self.over(memories, disk, inside, task, (End::Signaled(Signal::KILL), now))?;
        }
        Ok(())
    }

    /// 終わるプロセス `pid` の子は、その名前空間の番号 1 の子になる。始めの番号 1 の子なら、受け取られていない終わり方は捨てる。
    ///
    /// # 契約
    /// - 後: 子の親は引き取り手で、引き取り手には終わった子を知らせる @test(processes_behave_like_linux)
    pub(super) fn orphan<S: Store>(&mut self, disk: &mut Disk<S>, pid: u32) -> Result<(), End> {
        let reaper = match self.pids.reaper(pid) {
            Some(reaper) if reaper != pid => reaper,
            Some(_) | None => 1,
        };
        for child in self.tasks.processes() {
            let ended = match self.tasks.get_mut(child) {
                Some(Slot::Live(process)) => {
                    if process.state.member().parent == pid {
                        process.state.adopted(reaper);
                    }
                    false
                }
                Some(Slot::Zombie(zombie)) => {
                    let mine = zombie.process.member().parent == pid;
                    // (追う側がまだ受け取っていなければ、残して引き取り手の子にする)
                    if mine && zombie.tracer.is_some() {
                        zombie.process.adopted(reaper);
                    }
                    mine && zombie.tracer.is_none()
                }
                Some(Slot::Lent(_)) | None => false,
            };
            if !ended {
                continue;
            }
            let Some(Slot::Zombie(mut zombie)) = self.tasks.remove(child) else { continue };
            if reaper == 1 {
                self.pids.forget(child);
                disk.forget(child).map_err(broken)?;
            } else {
                zombie.process.adopted(reaper);
                self.report_ended(disk, child, *zombie)?;
            }
        }
        Ok(())
    }
}
