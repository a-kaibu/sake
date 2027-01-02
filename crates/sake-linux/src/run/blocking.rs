//! 待ちに入る呼び出し。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;

use super::options::{Memories, Step};
use super::Processes;
use crate::calls::{Interruption, Request, Service};
use crate::disk::Disk;
use crate::end::End;
use crate::input::Input;
use crate::machine::Machine;
use crate::mman::Waits;
use crate::run::table::{Pending, Task};

/// 待つ呼び出しと、その時の他のプロセスの様子。
#[derive(Clone, Copy)]
pub(super) struct Blocking {
    pub(super) request: Request,
    pub(super) waits: Waits,
    /// 他に進むものがあるか。
    pub(super) others: bool,
    /// このプロセスのスレッドが一つだけか。
    pub(super) sole: bool,
}

impl<M: Machine> Processes<M> {
    /// `task` の呼び出しが待つ。届いたシグナルがあれば、待たずに中断する。
    ///
    /// # 契約
    /// - 拒む: ホストか kome の失敗なら `End`
    /// - 後: シグナルが無ければ待ち、あれば中断の次の一歩 @test(handlers_run_like_linux)
    /// - 失敗: 変えうる self, task, host, input, disk — 途中まで処理して止まる (実行は終わる)
    pub(super) fn blocked<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, host: &mut H, input: &mut I, disk: &mut Disk<S>, Blocking { request, waits, others, sole }: Blocking) -> Result<Step, End> {
        let Some(restarts) = task.signals.interrupting(&task.process.handlers) else { return Ok(Step::Block(Pending { request, waits })) };
        let memory = memories.of(task.placed.process)?;
        let otherwise = Service { abi: M::ABI, memory, host, input, disk, number: task.thread, thread: &mut task.own, process: &mut task.process, signals: &mut task.signals, resumed: Some(waits), space: task.placed.process, futexes: &mut self.futexes, ipc: &mut self.ipc, pids: &mut self.pids, pages: &mut self.pages, notify: &mut self.notify, rings: &mut self.rings, listeners: &mut self.listeners, others, sole, renamed: &mut None }.interrupted(&request)?;
        if task.own.trace.is_some() && otherwise == Interruption::Sleeping {
            task.own.resumable = Some((request, waits));
        }
        Self::interrupted(memories, task, restarts, otherwise)
    }
}
