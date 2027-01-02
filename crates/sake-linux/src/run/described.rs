//! プロセスを `/proc` に見せる内容。

use crate::mman::Mappers;
use super::init;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use kome::ProcessId;
use sake_num::{Absent, OrAbsent as _};
use crate::thread::Thread;
use sake_linux_core::limits::Limits;
use sake_linux_core::persona::Persona;
use sake_linux_core::stat::Activity;
use sake_linux_core::status::{self, Sizes};

use super::table::{Slot, Task, View};
use super::{Memories, Processes, broken};
use crate::disk::Disk;
use crate::end::{End, state};
use crate::machine::Machine;
use crate::mman::Layout;

/// 番号の指すものの持つメモリ。
enum Holding {
    /// 誰も居ない。
    Nobody,
    /// 居るが、メモリを持たない。
    Nothing,
    /// この番地の空間を持つ。
    Space(ProcessId),
}

/// 空間 `space` の大きさ。
fn sizes_of<R: Region>(memories: &mut Memories<'_, R>, space: ProcessId) -> Result<Sizes, End> {
    let memory = memories.of(space)?;
    let (sizes, _) = memory.sizes()?;
    Ok(sizes)
}

impl<M: Machine> Processes<M> {
    /// プロセス `process` の引数の文字列のあった所 ([`ProcessMemory::argument_strings`])。居なければ `None`。
    pub(super) fn arguments(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, process: u32) -> Result<Option<(Vec<u8>, usize)>, End> {
        // (呼んだプロセスは、表から外れている)
        if process == task.process.number() {
            return Self::argument_strings(memories, &task.placed).map(Some);
        }
        match self.tasks.get(process) {
            None => Ok((process == init::INIT).then(|| (init::ARGUMENTS.to_vec(), init::ARGUMENTS.len()))),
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

    /// 番号 `number` がプロセスでない (長でないスレッドの) 番号なら、そのスレッドの様子。
    pub(super) fn lesser<'a>(&'a self, task: &'a Task<M::Cpu>, number: u32) -> Option<(View<'a, M::Cpu>, Activity)> {
        let own = task.process.number();
        if number == own || self.tasks.get(number).is_some() {
            return None;
        }
        let threads = self.tasks.population(own).saturating_add(1);
        if number == task.thread {
            return Some((task.view(threads), Activity::Running));
        }
        if let Some(entry) = self.tasks.sibling(own, number) {
            return Some((entry.view(&task.process, threads), entry.activity()));
        }
        let (state, entry) = self.tasks.thread(number)?;
        Some((entry.view(state, self.tasks.population(state.number())), entry.activity()))
    }

    /// 番号 `number` の属するプロセス。居なければ `number`。
    pub(super) fn process_behind(&self, task: &Task<M::Cpu>, number: u32) -> u32 {
        self.owner(task, number).absent(Absent::NotFound, number)
    }

    /// プロセス `process` の持つメモリ。番号 1 の init は、表に居ないときは何も持たない。
    fn holding(&self, task: &Task<M::Cpu>, process: u32) -> Result<Holding, End> {
        if process == task.process.number() {
            return Ok(Holding::Space(task.placed.process));
        }
        match self.tasks.get(process) {
            None => Ok(if process == init::INIT { Holding::Nothing } else { Holding::Nobody }),
            // (終わって受け取られていないプロセスには、対応が無い)
            Some(Slot::Zombie(_)) => Ok(Holding::Nothing),
            Some(Slot::Live(_) | Slot::Lent(_)) => self.leading_space(process),
        }
    }

    /// 生きているプロセス `process` の、先頭のスレッドの番地の空間。
    fn leading_space(&self, process: u32) -> Result<Holding, End> {
        let leader = self.tasks.leader(process).ok_or(state("スレッドの無いプロセス"))?;
        let (_, entry) = self.tasks.thread(leader).ok_or(state("スレッドの無いプロセス"))?;
        Ok(Holding::Space(entry.strand.placed.process))
    }

    /// プロセス `process` の番地の使い方から `show` の作る内容。居なければ `None`、メモリを持たなければ空。
    fn laid(&self, memories: &Memories<'_, M::Region>, task: &Task<M::Cpu>, process: u32, show: impl FnOnce(&Layout) -> Result<Vec<u8>, End>) -> Result<Option<Vec<u8>>, End> {
        self.in_space(task, process, |space| show(memories.layouts.get(&space).ok_or(state("番地の使い方の無いプロセス"))?))
    }

    /// プロセス `process` の番地の空間から `show` の作る内容。居なければ `None`、メモリを持たなければ空。
    fn in_space(&self, task: &Task<M::Cpu>, process: u32, show: impl FnOnce(ProcessId) -> Result<Vec<u8>, End>) -> Result<Option<Vec<u8>>, End> {
        match self.holding(task, process)? {
            Holding::Nobody => Ok(None),
            Holding::Nothing => Ok(Some(Vec::new())),
            Holding::Space(space) => show(space).map(Some),
        }
    }

    /// プロセス `process` の `/proc/<番号>/maps` の内容。居なければ `None`。
    pub(super) fn maps<S: Store>(&self, memories: &Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, process: u32) -> Result<Option<Vec<u8>>, End> {
        self.laid(memories, task, process, |layout| layout.listed(|file| disk.files.mapped(file).map_err(broken)))
    }

    /// プロセス `process` の `/proc/<番号>/smaps` の内容。居なければ `None`。分け合うページは、全ての空間の対応づけで数える。
    pub(super) fn smaps<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, process: u32) -> Result<Option<Vec<u8>>, End> {
        self.in_space(task, process, |space| {
            let mut mappers = Mappers::default();
            let spaces: Vec<ProcessId> = memories.layouts.keys().copied().collect();
            for other in spaces {
                memories.of(other)?.add_mappers(&mut mappers)?;
            }
            memories.of(space)?.listed_with_sizes(&mappers, |file| disk.files.mapped(file).map_err(broken))
        })
    }

    /// プロセス `process` の `/proc/<番号>/auxv` の内容。居なければ `None`。
    pub(super) fn auxiliary(&self, memories: &Memories<'_, M::Region>, task: &Task<M::Cpu>, process: u32) -> Result<Option<Vec<u8>>, End> {
        self.laid(memories, task, process, |layout| Ok(layout.auxiliary().to_vec()))
    }

    /// プロセス `process` の `/proc/<番号>/statm` の内容。居なければ `None`。
    pub(super) fn statm(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, process: u32) -> Result<Option<Vec<u8>>, End> {
        let sizes = match self.holding(task, process)? {
            Holding::Nobody => return Ok(None),
            Holding::Nothing => Sizes::default(),
            Holding::Space(space) => sizes_of(memories, space)?,
        };
        Ok(Some(status::statm(&sizes)))
    }

    /// プロセス `process` の `/proc/<番号>/limits` の内容。居なければ `None`。
    pub(super) fn resource_limits(&self, task: &Task<M::Cpu>, process: u32) -> Result<Option<Vec<u8>>, End> {
        if process == task.process.number() {
            return Ok(Some(task.process.limits.listed()));
        }
        Ok(match self.tasks.get(process) {
            None => (process == init::INIT).then(|| Limits::default().listed()),
            Some(Slot::Zombie(zombie)) => Some(zombie.process.limits.listed()),
            Some(Slot::Live(live)) => Some(live.state.limits.listed()),
            Some(Slot::Lent(_)) => {
                let leader = self.tasks.leader(process).ok_or(state("スレッドの無いプロセス"))?;
                let (held, _) = self.tasks.thread(leader).ok_or(state("スレッドの無いプロセス"))?;
                Some(held.limits.listed())
            }
        })
    }

    /// 番号 `number` の見るスレッドが自分について持つもの。長の番号には、先に終わった長のものが残る。表に居なければ無い。
    fn thread_numbered<'a>(&'a self, task: &'a Task<M::Cpu>, number: u32) -> Option<&'a Thread> {
        if let Some((view, _)) = self.lesser(task, number) {
            return Some(view.own);
        }
        if number == task.process.number() {
            return Some(match (self.leading(task), &task.process.departed) {
                (Some((view, _)), _) => view.own,
                (None, Some(departed)) => departed,
                (None, None) => &task.own,
            });
        }
        Some(match self.tasks.get(number)? {
            Slot::Zombie(zombie) => &zombie.own,
            Slot::Live(live) if let Some(departed) = &live.state.departed => departed,
            Slot::Live(_) | Slot::Lent(_) => &self.tasks.thread(self.tasks.leader(number)?)?.1.strand.own,
        })
    }

    /// `/proc/<番号>/personality` の一行。
    pub(super) fn persona_of(&self, task: &Task<M::Cpu>, number: u32) -> Option<Vec<u8>> {
        // (init は旗を替えていない)
        let persona = match self.thread_numbered(task, number) {
            Some(thread) => thread.persona,
            None if number == init::INIT => Persona::default(),
            None => return None,
        };
        Some(format!("{:08x}\n", persona.value()).into_bytes())
    }

    /// プロセス `process` の `/proc/<番号>/comm` の内容。居なければ `None`。
    pub(super) fn name(&self, task: &Task<M::Cpu>, process: u32) -> Option<Vec<u8>> {
        let name = match self.thread_numbered(task, process) {
            Some(thread) => thread.name(),
            None if process == init::INIT => return Some(init::NAMED.to_vec()),
            None => return None,
        };
        let mut text = name.split(|byte| *byte == 0).next().absent_default(Absent::Empty).to_vec();
        text.push(b'\n');
        Some(text)
    }
}
