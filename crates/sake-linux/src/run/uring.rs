//! io_uring の待っている要求を進める。終わったスレッドの要求を取り消し、起きたことの答えを置き、使えるようになった操作は出した
//! スレッドのメモリと記述子で行う (Linux の task_work)。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;

use super::options::Memories;
use super::{Processes, broken};
use crate::calls::{self, Service, since_1970};
use crate::mman::Failure;
use crate::disk::Disk;
use crate::end::{End, Unsupported, state};
use crate::input::Input;
use crate::machine::Machine;

/// io_uring_enter(2) の番号 (扱わない使い方を知らせる)。
const ENTER: u32 = 426;

impl<M: Machine> Processes<M> {
    /// io_uring の待っている要求のうち、終わったものの答えを置く。何かが進めば `true`。
    ///
    /// # 契約
    /// - 拒む: 扱わない使い方、ホストか kome の失敗なら `End`
    /// - 後: ファイルは呼ぶ前のプロセスのもの @test(uring::rings_talk_over_sockets_like_linux)
    pub(super) fn settle_rings<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>) -> Result<bool, End> {
        if !self.rings.waiting() {
            return Ok(false);
        }
        // (分け合うメモリはどの空間からも同じに読み書きできる)
        let Some(&process) = memories.layouts.keys().next() else { return Ok(false) };
        let now = calls::instants(host.now().nanos(), host.wall());
        let tasks = &self.tasks;
        let mut moved = self.rings.leave_orphans(&mut memories.spaces.of(process), |thread| tasks.thread(thread).is_some())?;
        moved |= calls::settle_rings(&mut self.rings, (&mut memories.spaces.of(process), disk, input), now)?;
        let before = disk.files.current_process();
        for thread in self.rings.submitters() {
            let number = match self.tasks.thread(thread) {
                Some((held, _)) if held.job.halted().is_none() => held.number(),
                Some(_) | None => continue,
            };
            disk.files.switch(sake_files::Process(number)).map_err(broken)?;
            let Some((mut task, run)) = self.tasks.take(thread) else { return Err(state("要求を出したスレッドが表に無い")) };
            let memory = memories.of(task.placed.process)?;
            let sole = self.tasks.population(task.process.number()) == 0;
            let mut renamed = None;
            let mut service = Service { abi: M::ABI, memory, host, input, disk, number: task.thread, thread: &mut task.own, process: &mut task.process, signals: &mut task.signals, resumed: None, space: task.placed.process, futexes: &mut self.futexes, ipc: &mut self.ipc, pids: &mut self.pids, pages: &mut self.pages, notify: &mut self.notify, rings: &mut self.rings, listeners: &mut self.listeners, others: true, sole, renamed: &mut renamed };
            let (ran, killed) = match service.ring_run() {
                Ok(ran) => ran,
                Err(Failure::End(end)) => return Err(end),
                Err(Failure::Unsupported(case)) => return Err(End::Unsupported(Unsupported::Use { call: ENTER, case })),
                Err(Failure::Errno(_) | Failure::Waits(_) | Failure::Killed(_)) => return Err(state("待たせた操作の行い直しが答えの外で終わった")),
            };
            moved |= ran;
            // (行い直しは、出したスレッドの task_work)
            if ran {
                self.rings.note(vec![thread]);
            }
            if let Some(renaming) = renamed {
                self.rename_sibling(&mut task, &renaming);
            }
            self.deliver_raised(Some(&mut task), disk);
            match killed {
                Some(signal) => {
                    let now = since_1970(host.wall()).seconds;
                    self.seconds = now;
                    self.over(memories, disk, number, task, (End::Signaled(signal), now))?;
                }
                None => self.tasks.put(task, run),
            }
        }
        disk.files.switch(before).map_err(broken)?;
        moved |= match self.rings.announce((&mut memories.spaces.of(process), &mut disk.files)) {
            Ok(told) => told,
            Err(Failure::End(end)) => return Err(end),
            Err(Failure::Unsupported(case)) => return Err(End::Unsupported(Unsupported::Use { call: ENTER, case })),
            Err(Failure::Errno(_) | Failure::Waits(_) | Failure::Killed(_)) => return Err(state("eventfd への知らせが答えの外で終わった")),
        };
        Ok(moved)
    }
}
