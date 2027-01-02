//! 利用者ごとのプロセスとスレッドの数の上限 (`RLIMIT_NPROC`)。

use sake_linux_core::userns::Global;

use crate::calls::Renaming;
use crate::end::End;
use crate::machine::Machine;
use crate::thread::Crowding;

use super::options::{Memories, Step};
use super::Processes;
use super::table::Task;

impl<M: Machine> Processes<M> {
    /// 利用者 `user` のスレッドと、受け取られていないプロセスの数。順番の来ている `running` と、実行の外のプロセスも数える。
    fn owned(&self, running: &Task<M::Cpu>, user: Global) -> u64 {
        let mut owned = self.tasks.owned_by(user).saturating_add(u64::from(running.own.user() == user));
        for holder in &self.outsiders {
            if holder.user == user.number() {
                owned = owned.saturating_add(1);
            }
        }
        owned
    }

    /// `parent` が子のプロセスかスレッドを作ってよいか。
    ///
    /// # 契約
    /// - 後: 特権が無く、利用者の持つ数が今の上限に達していれば偽 @test(processes_behave_like_linux) @test(a_new_user_is_limited_like_linux)
    pub(super) fn admits(&self, parent: &Task<M::Cpu>) -> bool {
        parent.process.identity(&parent.own).superuser() || self.owned(parent, parent.own.user()) < parent.process.limits.processes()
    }

    /// 呼び出しの前に、上限を超えた利用者に替わったスレッドが、まだ超えているかを数え直す。
    pub(super) fn recount(&self, task: &mut Task<M::Cpu>) {
        if task.own.crowding != Crowding::Within {
            let over = self.owned(task, task.own.user()) > task.process.limits.processes();
            task.own.crowding = Crowding::Flagged { over };
        }
    }

    /// 呼び出しが利用者を `before` から替えていれば、替わった先の利用者のプロセスが多過ぎるかを覚える。
    ///
    /// # 契約
    /// - 後: 特権の無い利用者に替わり、その利用者が他に今の上限より多く持っていれば、超えていると覚える @test(a_new_user_is_limited_like_linux)
    pub(super) fn switched(&self, task: &mut Task<M::Cpu>, before: Global) {
        let user = task.own.user();
        if user != before && !task.process.identity(&task.own).superuser() && self.owned(task, user).saturating_sub(1) > task.process.limits.processes() {
            task.own.crowding = Crowding::Flagged { over: true };
        }
    }

    /// 呼んだスレッド `task` の、同じプロセスの他のスレッドの名前を変える。
    pub(super) fn rename_sibling(&mut self, task: &mut Task<M::Cpu>, renaming: &Renaming) {
        let own = task.process.number();
        if let Some(entry) = self.tasks.sibling_mut(own, renaming.thread) {
            entry.strand.own.rename(&renaming.name);
        } else if renaming.thread == own && let Some(departed) = &mut task.process.departed {
            departed.rename(&renaming.name);
        }
    }

    /// 他のスレッドの名前を変えてから、答え `value` を戻す。
    pub(super) fn renamed(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, (renaming, value): (&Renaming, u64)) -> Result<Step, End> {
        self.rename_sibling(task, renaming);
        Self::answer(memories, task, value)
    }
}
