//! PID の名前空間の番号 1 の決まり: 番号 1 が終わると中の全部が終わり、親の居なくなった子は番号 1 が引き取り、終わった名前空間には何も生まれない。

use sake_files::store::Store;

use sake_linux_core::clone::Entering;
use sake_linux_core::userns::places::Place;
use sake_linux_core::userns::table::{Credentials, Fork};

use crate::calls::Kind;
use crate::disk::{Disk, Entry, Who};
use crate::end::{End, Signal, state};
use crate::errno::Errno;
use crate::machine::Machine;
use super::options::Memories;
use super::table::{Slot, Strand};
use super::{Processes, broken};

impl<M: Machine> Processes<M> {
    /// 作る `born` に番号を振る。`apart` なら、持ち主が `owner` の新しい PID の名前空間の番号 1 にする。
    pub(super) fn number_born(&mut self, born: Fork, (kind, apart): (Kind, bool), owner: Place) -> Result<(), End> {
        match kind {
            Kind::Thread => self.pids.spawn_thread(born),
            // (呼び出しの側で確かめた後なので、断られるのは内部の食い違い)
            Kind::Process { .. } if apart => self.pids.fork_apart(born, owner).map_err(|_| state("PID の名前空間を作れない"))?,
            Kind::Process { .. } => self.pids.fork(born),
        }
        Ok(())
    }

    /// 作った `who` を、旗の頼む新しい名前空間に入れ、`/proc` のリンクを合わせる。`parent` は作ったプロセス。
    pub(super) fn enter_spawned<S: Store>(&mut self, disk: &mut Disk<S>, (parent, who): (u32, Who), child: &Strand<M::Cpu>, entering: Entering) -> Result<(), End> {
        let ids = child.own.credentials();
        let own = Credentials { user: ids.user, group: ids.group };
        // (呼び出しの側で確かめた後なので、断られるのは内部の食い違い)
        disk.enter(who, own, entering, &mut self.ipc).map_err(unentered)?;
        if who.thread != who.process {
            return Ok(());
        }
        // (新しい PID の名前空間の持ち主は、同時に作った利用者の名前空間)
        if entering.pid {
            self.pids.adopt_owner(who.thread, disk.users.place(who.process));
        }
        disk.settle_pid(who.process, &self.pids).map_err(broken)?;
        // (番号 1 が生まれると、親の `pid_for_children` が指せるようになる)
        disk.settle_pid(parent, &self.pids).map_err(broken)
    }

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
            // (表に無いものは、もう終わっている)
            let Some((task, _)) = self.tasks.take(thread) else { continue };
            let inside = task.process.number();
            disk.files.switch(sake_files::Process(inside)).map_err(broken)?;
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

/// 作った子が名前空間に入れないことは、呼び出しの側で確かめた後なので内部の食い違い。
const fn unentered(entry: Entry) -> End {
    match entry {
        Entry::Refused(_) => state("名前空間に入れない"),
        Entry::Files(refused) => broken(refused),
    }
}
