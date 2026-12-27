//! プロセスを `/proc` に見せる内容。

use sake_files::store::Store;
use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::stat::Activity;

use super::table::{self, Slot, Task, View};
use super::{Memories, Processes, broken};
use crate::disk::Disk;
use crate::end::{End, state};
use crate::machine::Machine;
use crate::thread::ProcessState;

impl<M: Machine> Processes<M> {
    /// プロセス `process` の引数の文字列のあった所 ([`ProcessMemory::argument_strings`])。居なければ `None`。
    pub(super) fn arguments(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, process: u32) -> Result<Option<(Vec<u8>, usize)>, End> {
        // (呼んだプロセスは、表から外れている)
        if process == task.process.number() {
            return Self::argument_strings(memories, &task.placed).map(Some);
        }
        match self.tasks.get(process) {
            None => Ok(None),
            // (終わって受け取られていないプロセスには、引数の並びが無い)
            Some(Slot::Zombie(_)) => Ok(Some((Vec::new(), 0))),
            Some(Slot::Live(_) | Slot::Lent(_)) => {
                let leader = self.tasks.leader(process).ok_or(state("スレッドの無いプロセス"))?;
                let (_, entry) = self.tasks.thread(leader).ok_or(state("スレッドの無いプロセス"))?;
                Self::argument_strings(memories, &entry.strand.placed).map(Some)
            }
        }
    }

    /// 呼んだプロセスの長のスレッドの様子。長が先に終わっていれば `None`。
    pub(super) fn leading<'a>(&'a self, task: &'a Task<M::Cpu>) -> Option<(View<'a, M::Cpu>, Activity)> {
        let pid = task.process.number();
        let threads = self.tasks.population(pid).saturating_add(1);
        if task.thread == pid {
            return Some((task.view(threads), Activity::Running));
        }
        let entry = self.tasks.sibling(pid, pid)?;
        Some((entry.view(&task.process, threads), entry.activity()))
    }

    /// プロセス `process` の `/proc/<番号>/maps` の内容。居なければ `None`。
    pub(super) fn maps<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, process: u32) -> Result<Option<Vec<u8>>, End> {
        let space = if process == task.process.number() {
            task.placed.process
        } else {
            match self.tasks.get(process) {
                None => return Ok(None),
                // (終わって受け取られていないプロセスには、対応が無い)
                Some(Slot::Zombie(_)) => return Ok(Some(Vec::new())),
                Some(Slot::Live(_) | Slot::Lent(_)) => {
                    let leader = self.tasks.leader(process).ok_or(state("スレッドの無いプロセス"))?;
                    let (_, entry) = self.tasks.thread(leader).ok_or(state("スレッドの無いプロセス"))?;
                    entry.strand.placed.process
                }
            }
        };
        let layout = memories.layouts.get(&space).ok_or(state("番地の使い方の無いプロセス"))?;
        layout.listed(|file| disk.files.mapped(file).map_err(broken)).map(Some)
    }

    /// プロセス `process` の `/proc/<番号>/comm` の内容。居なければ `None`。
    pub(super) fn name(&self, task: &Task<M::Cpu>, process: u32) -> Option<Vec<u8>> {
        let name = if process == task.process.number() {
            match (self.leading(task), task.process.departed) {
                (Some((view, _)), _) => view.own.name(),
                (None, Some(departed)) => departed.name(),
                (None, None) => task.own.name(),
            }
        } else {
            match self.tasks.get(process)? {
                Slot::Zombie(zombie) => zombie.own.name(),
                Slot::Live(table::Process { state: ProcessState { departed: Some(departed), .. }, .. }) => departed.name(),
                Slot::Live(_) | Slot::Lent(_) => self.tasks.thread(self.tasks.leader(process)?)?.1.strand.own.name(),
            }
        };
        let mut text = name.split(|byte| *byte == 0).next().absent_default(Absent::Empty).to_vec();
        text.push(b'\n');
        Some(text)
    }
}
