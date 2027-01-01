//! thread を一歩ずつ進め、止まった訳を処理する。

use sake_linux_core::memory_lock::Allowance;
use crate::mman::Layout;
use crate::mman::Opened;
use super::broken;
use super::ringing;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_process::abort::{Spent, remaining};
use sake_process::space::Spaces;
use crate::calls::{self, smallest_stack, since_1970, Interruption};
use crate::disk::Disk;
use sake_linux_core::priority::Niceness;
use crate::end::{End, Signal, Unsupported, state};
use crate::input::Input;
use crate::machine::{Delivered, Machine, Resumed, Return, Stop};
use crate::errno::Errno;
use crate::signals::{Cause, Change, Due, Standing};
use crate::usage::Usage as Used;
use super::options::{Options, Progress, Memories, Step};
use crate::run::table::{Run, Task};
use super::{Processes, failure};
use sake_linux_core::ptrace::{Origin, Stop as Halt};

impl<M: Machine> Processes<M> {
    /// kome の知らせを処理し、順番の来ているプロセスの実行権を一度借りて進める。
    ///
    /// # 契約
    /// - 後: 進めた結果。`Waiting` は [`Options::yields`] のときだけ
    /// - 失敗: 変えうる self, spaces, host, input, disk — 途中まで処理して止まる
    pub fn advance<H: Clock + Console + Control, I: Input, S: Store>(&mut self, spaces: &mut Spaces<M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options) -> Result<Progress, End> {
        self.settle_rings(spaces, host, input, disk)?;
        let mut layouts = std::mem::take(&mut self.layouts);
        let progress = self.synced(&mut Memories { spaces, layouts: &mut layouts, orphans: Vec::new() }, host, input, disk, options);
        self.layouts = layouts;
        let progress = progress?;
        self.release_mapped(disk)?;
        self.release_rings(spaces, disk)?;
        Ok(progress)
    }

    /// [`Processes::turn`] の後で、呼び出しが映す所へ書いた分と、ファイルの変更を揃える。
    fn synced<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options) -> Result<Progress, End> {
        let progress = self.turn(memories, host, input, disk, options)?;
        self.pages.sync(memories, &mut disk.files, Opened::Kept)?;
        self.pages.release(memories, &mut disk.files)?;
        Ok(progress)
    }

    /// io_uring の待っている要求のうち、終わったものの答えを置く。
    fn settle_rings<H: Clock + Console + Control, I: Input, S: Store>(&mut self, spaces: &mut Spaces<M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>) -> Result<(), End> {
        if !self.rings.waiting() {
            return Ok(());
        }
        // (分け合うメモリはどの空間からも同じに読み書きできる)
        let Some(&process) = self.layouts.keys().next() else { return Ok(()) };
        let monotonic = host.now().nanos();
        let now = calls::instants(monotonic, host.wall());
        calls::settle_rings(&mut self.rings, (&mut spaces.of(process), disk, input), now)
    }

    /// どの空間も写さなくなったファイルを手放し、閉じたことを見張りに知らせる。
    fn release_mapped<S: Store>(&mut self, disk: &mut Disk<S>) -> Result<(), End> {
        let mut unmapped = self.layouts.is_empty();
        for layout in self.layouts.values_mut() {
            unmapped |= layout.take_unmapped();
        }
        if unmapped || disk.files.has_fresh_mappings() {
            let live: sake_ordered::BTreeSet<u32> = self.layouts.values().flat_map(Layout::mapped_files).collect();
            disk.files.unmap_except(&live).map_err(broken)?;
            self.notify.settle(&mut disk.files);
        }
        Ok(())
    }

    /// どの記述子も指さず、どの番地にも置いていない io_uring の輪を手放す。
    fn release_rings<S: Store>(&mut self, spaces: &mut Spaces<M::Region>, disk: &mut Disk<S>) -> Result<(), End> {
        if self.rings.is_empty() {
            return Ok(());
        }
        let mapped: sake_ordered::BTreeSet<u64> = self.layouts.values().flat_map(Layout::mapped_queues).collect();
        self.rings.release((spaces, &mut disk.files), &mapped)
    }

    /// [`Processes::advance`] の中身。区画は `self` の外に置いて、`self` と別に借りる。
    pub(super) fn turn<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options) -> Result<Progress, End> {
        let pid = self.running;
        // (入力を待って戻った後は、順番の来ているプロセスが無い)
        if !self.tasks.thread(pid).is_some_and(|(_, entry)| entry.run == Run::Ready) {
            return self.schedule(memories, host, input, disk, options, pid);
        }
        let Some((mut task, Run::Ready)) = self.tasks.take(pid) else {
            return Err(state("順番の来たプロセスが進められない"));
        };
        let slice = task.own.niceness.slice(options.slice);
        let left = remaining(host, Spent { steps: self.steps, limit: options.step_limit })?.min(slice.saturating_sub(self.used).max(1));
        let step = self.step(memories, &mut task, host, input, disk, (options, left))?;
        match self.part(&mut task, step)? {
            Step::Again => {
                if self.used >= slice && self.tasks.count(|run, _| run == Run::Ready) > 0 {
                    task.spend(Used { involuntary: 1, ..Used::default() });
                }
                self.tasks.put(task, Run::Ready);
                if self.used < slice {
                    return Ok(Progress::Ran);
                }
            }
            Step::Wait(wanted) => {
                task.spend(Used { voluntary: 1, ..Used::default() });
                self.tasks.put(task, Run::Waiting(wanted));
            }
            Step::Suspend => {
                task.spend(Used { voluntary: 1, ..Used::default() });
                self.tasks.put(task, Run::Suspended);
            }
            Step::Block(pending) => {
                task.spend(Used { voluntary: 1, ..Used::default() });
                self.tasks.put(task, Run::Blocked(pending));
            }
            Step::Over(end) => {
                let process = task.process.number();
                let now = since_1970(host.wall()).seconds;
                self.seconds = now;
                self.over(memories, disk, process, task, (end, now))?;
            }
            Step::Halt(signal) => self.halt(task, signal),
            Step::Traced(stop) => self.trace_halt(task, stop),
            Step::Left(departure) => {
                let now = since_1970(host.wall()).seconds;
                self.seconds = now;
                self.left(memories, disk, task, (departure.end(), now))?;
            }
        }
        self.schedule(memories, host, input, disk, options, pid)
    }

    /// `task` を、`left` 個までの命令と、そこで止まった理由の処理だけ進める。
    pub(super) fn step<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, host: &mut H, input: &mut I, disk: &mut Disk<S>, (options, left): (Options, u64)) -> Result<Step, End> {
        // (追われていれば、止まる所と、追う側の注ぎ込んだシグナルが先)
        if let Some(step) = self.traced(memories, task, host, input, disk, options)? {
            return Ok(step);
        }
        // (カーネルから命令へ戻る前に、残っているシグナルを配る)
        while let Some(due) = task.signals.due(&mut task.process.handlers) {
            match due {
                Due::Ends(signal) => return Ok(Step::Over(End::Signaled(signal))),
                Due::Stops(signal) => {
                    if !self.discards_stop(task, signal) {
                        return Ok(Step::Halt(signal));
                    }
                }
                Due::Catch(signal, cause) => {
                    let Some(cause) = ringing::delivered(&mut task.process, cause, host.now().nanos()) else { continue };
                    if let Some(end) = Self::signalled(memories, task, signal, Some(cause))? {
                        return Ok(Step::Over(end));
                    }
                }
                Due::Traps(signal) => return Self::trace_stop(task, Halt::Group(signal)),
                Due::Reports(signal, cause) => {
                    let Some(cause) = ringing::delivered(&mut task.process, cause, host.now().nanos()) else { continue };
                    return Self::trace_stop(task, Halt::Signal(signal, Origin::Queued(cause)));
                }
            }
        }
        // (どの関数も受けなかった中断は、やり直す)
        Self::settle_call(task, None);
        let mut memory = memories.of(task.placed.process)?;
        // (空間を分け合うプロセスは上限が違いうるので、進めるプロセスの上限にする)
        memory.obey(&task.process.limits);
        memory.allow_locks(Allowance { limit: task.process.limits.locked_memory(), privileged: task.process.identity(&task.own).user == 0 });
        let before = host.now().nanos();
        let (stop, steps) = self.machine.turn(&mut task.placed.cpu, &mut memory, task.placed.thread, host, left)?;
        // (命令の書いた映す所を、呼び出しがファイルを読む前に戻す。失敗で止まった命令はやり直すので、書けるままにする)
        let after = if matches!(stop, Stop::Fault { .. }) { Opened::Kept } else { Opened::Closed };
        self.pages.sync(memories, &mut disk.files, after)?;
        let mut memory = memories.of(task.placed.process)?;
        let ran = host.now().nanos().saturating_sub(before);
        task.spend(Used { time: ran, ..Used::default() });
        self.busy = self.busy.saturating_add(ran);
        if task.own.niceness > Niceness::default() {
            self.niced = self.niced.saturating_add(ran);
        }
        self.steps = self.steps.saturating_add(steps);
        self.used = self.used.saturating_add(steps);
        match stop {
            Stop::Budget => Ok(Step::Again),
            Stop::Resume => Self::resume(memories, task),
            Stop::Call(request) => {
                if let Some(entered) = Self::enter_call(task) {
                    return entered;
                }
                self.call(memories, task, host, input, disk, (options, request, None))
            }
            Stop::Fault { at, access } => {
                if memory.touch(at, access)? {
                    task.spend(Used { faults: 1, ..Used::default() });
                    M::returned(&mut task.placed.cpu);
                    return Self::resume(memories, task);
                }
                M::faulted(&mut task.placed.cpu, &mut memory, at, access)?;
                let signal = if memory.past_file(at, access) { Signal::BUS } else { Signal::SEGMENTATION };
                Self::faulted(memories, task, signal)
            }
            Stop::Failed(signal) => Self::faulted(memories, task, signal),
        }
    }

    /// 命令の失敗のシグナル `signal` を配って、実行を続けるか終える。
    pub(super) fn failed(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, signal: Signal) -> Result<Step, End> {
        match Self::signalled(memories, task, signal, None)? {
            Some(end) => Ok(Step::Over(end)),
            None => Self::resume(memories, task),
        }
    }

    /// シグナル `signal` をゲストの関数へ配る。`cause` は送られた原因で、`None` は直前の命令の例外。終わるなら、その終わり方。
    ///
    /// # 契約
    /// - 拒む: この CPU で移れない関数なら `Unsupported::Handler`
    /// - 後: ゲストの関数が受けるなら、次に実行するのは関数。受けないなら、シグナルでの終わり。枠を置けなければ SIGSEGV を配る @test(handlers_run_like_linux) @test(faults_end_with_the_same_signal_as_linux)
    /// - 失敗: 変えうる memories, task — 枠の一部を書いた後で終わる
    pub(super) fn signalled(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, mut signal: Signal, mut cause: Option<Cause>) -> Result<Option<End>, End> {
        loop {
            let Some(caught) = task.signals.catch(&mut task.process.handlers, signal) else { return Ok(Some(End::Signaled(signal))) };
            let mut memory = memories.of(task.placed.process)?;
            match M::deliver(&mut task.placed.cpu, &mut memory, &caught, cause)? {
                Delivered::Entered => {
                    task.signals.entered(&caught);
                    M::returned(&mut task.placed.cpu);
                    return Ok(None);
                }
                Delivered::Overflowed => {
                    if signal == Signal::SEGMENTATION {
                        task.process.handlers.surrender(signal);
                    }
                    // (カーネルが送る SIGSEGV は SI_KERNEL)
                    (signal, cause) = (Signal::SEGMENTATION, Some(Cause::Fault { code: 0x80, address: 0 }));
                }
                Delivered::Refused => return Err(End::Unsupported(Unsupported::Handler { pc: M::pc(&task.placed.cpu), signal })),
            }
        }
    }

    /// 待っている呼び出しを、届いたシグナルが中断する。`restartable` はやり直せる呼び出しか、`otherwise` は中断の答え。
    ///
    /// # 契約
    /// - 後: 動作が `SA_RESTART` でやり直せる呼び出しは、戻ったらもう一度行う。他は `otherwise` を答える。どちらも実行待ち @test(handlers_run_like_linux)
    pub(super) fn interrupted(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, restarts: bool, otherwise: Interruption) -> Result<Step, End> {
        let traced = task.own.trace.is_some();
        match otherwise {
            // (追われていれば、やり直すかは追う側がシグナルを見た後で決める)
            Interruption::Restartable if traced => Self::suspend_call(task, crate::machine::Interrupted::Restart),
            Interruption::Unhandled if traced => Self::suspend_call(task, crate::machine::Interrupted::Unhandled),
            Interruption::Sleeping if traced => Self::suspend_call(task, crate::machine::Interrupted::Block),
            Interruption::Restartable if restarts => M::restart(&mut task.placed.cpu),
            Interruption::Restartable | Interruption::Unhandled | Interruption::Sleeping => M::answer(&mut task.placed.cpu, failure(Errno::Interrupted)),
            Interruption::Answer(value) => M::answer(&mut task.placed.cpu, value),
        }
        M::returned(&mut task.placed.cpu);
        Self::resume(memories, task)
    }

    /// 関数から戻る呼び出し。
    ///
    /// # 契約
    /// - 後: 枠の状態から続く。戻れなければ SIGSEGV を配る @test(handlers_run_like_linux)
    pub(super) fn returns(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, form: Return) -> Result<Step, End> {
        let mut memory = memories.of(task.placed.process)?;
        M::returned(&mut task.placed.cpu);
        match M::resumed(&mut task.placed.cpu, &mut memory, form)? {
            Resumed::Whole(restored) => {
                task.signals.block(Change::Replace, restored.blocked);
                if let Some(stack) = restored.stack {
                    // (戻せない設定は、今のまま)
                    match task.signals.set_stack(stack, Standing { pointer: restored.pointer, smallest: smallest_stack(M::ABI) }) {
                        Ok(()) | Err(_) => {}
                    }
                }
                Self::resume(memories, task)
            }
            Resumed::Broken => {
                task.process.handlers.surrender(Signal::SEGMENTATION);
                Ok(Step::Over(End::Signaled(Signal::SEGMENTATION)))
            }
        }
    }
}
