//! 次に動く thread を選び、待ち、プログラムを入れ替える。

use crate::stack::Identity;
use std::ffi::CString;
use kome::Instant;
use crate::calls::timer::ringing;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use crate::calls::{since_1970, Interruption, Loaded};
use crate::disk::Disk;
use sake_linux_core::userns::places::Renumbering;
use sake_linux_core::system::Passed;
use sake_linux_core::schedule::{self, Idle, Reap};
use crate::end::{End, Signal, Unsupported, state};
use crate::input::{Input, Span};
use crate::machine::Machine;
use crate::stack::Contents;
use super::options::{Options, Progress, Memories, Step};
use crate::run::table::{Run, Task};
use super::{Processes, place, broken};

impl<M: Machine> Processes<M> {
    /// 番号 `after` の次から順に、進められるプロセスを探して順番を渡す。待っているものは、答えが決まれば進められる。途中で待つ呼び出しは、順番ごとに
    /// 続ける。進められるものが一つも残っていなければ、始めのプロセスの終わり方。
    ///
    /// # 契約
    /// - 拒む: 残ったプロセスのどれも進めなければ、待っている呼び出しの扱わない使い方
    /// - 後: 順番の来たプロセスは実行待ちで、ファイルもそのプロセスのもの。全て終わっていれば始めのプロセスの終わり方 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, host, input, disk — 途中まで進めて止まる (実行は終わる)
    pub(super) fn schedule<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options, after: u32) -> Result<Progress, End> {
        let active = self.active();
        self.load.advance(Passed { now: host.now().nanos(), active });
        loop {
            let order = self.turns.rotated(schedule::turns(self.tasks.threads().into_iter(), after));
            // 順番を渡せなくても、何かが進んだか。
            let mut moved = self.settle_rings(memories, host, input, disk)?;
            let now = host.now().nanos();
            for thread in order {
                self.tasks.defer(thread);
                moved |= self.ring(thread, now)?;
                moved |= self.stop_sleeper(thread);
                let (ready, process) = match self.tasks.thread(thread) {
                    // (追われているスレッドは、グループの停止の中でも追う側が進める)
                    Some((held, entry)) if held.job.halted().is_some() && entry.strand.own.trace.is_none() => continue,
                    Some((held, entry)) => (
                        match entry.run {
                            Run::Ready | Run::Blocked(_) => true,
                            Run::Waiting(wanted) => entry.strand.signals.interrupting(&held.handlers).is_some() || self.reap(held.number(), held.member().group, wanted) != Reap::Wait,
                            Run::Suspended => false,
                            // (追う側を待つスレッドは、SIGKILL だけが起こす)
                            Run::Traced => (entry.strand.signals.killed(&held.handlers) && entry.strand.own.parting.is_none()) || (entry.strand.signals.trapped() && entry.strand.own.trace.is_some_and(|tracee| tracee.listening())),
                        },
                        held.number(),
                    ),
                    None => continue,
                };
                if !ready {
                    continue;
                }
                disk.files.switch(sake_files::Process(process)).map_err(broken)?;
                if thread != self.running {
                    self.switches = self.switches.saturating_add(1);
                }
                self.running = thread;
                self.used = 0;
                match self.tasks.take(thread) {
                    Some((task, Run::Ready | Run::Traced)) => {
                        self.tasks.put(task, Run::Ready);
                        return Ok(Progress::Ran);
                    }
                    Some((mut task, Run::Waiting(wanted))) => {
                        // (終わった子があれば受け取る。無ければ、届いたシグナルが中断する)
                        if let Some(value) = self.collect(memories, &mut task, disk, wanted)? {
                            Self::answer(memories, &mut task, value)?;
                        } else {
                            let restarts = task.signals.interrupting(&task.process.handlers).ok_or(state("決まった答えが無い"))?;
                            Self::interrupted(memories, &mut task, restarts, Interruption::Restartable)?;
                        }
                        self.tasks.put(task, Run::Ready);
                        return Ok(Progress::Ran);
                    }
                    Some((mut task, Run::Blocked(pending))) => match self.call(memories, &mut task, host, input, disk, (options, pending.request, Some(pending.waits)))? {
                        Step::Again => {
                            self.tasks.put(task, Run::Ready);
                            return Ok(Progress::Ran);
                        }
                        Step::Block(again) => {
                            moved |= again.waits.done != pending.waits.done;
                            self.tasks.put(task, Run::Blocked(again));
                        }
                        Step::Over(end) => {
                            moved = true;
                            let now = since_1970(host.wall()).seconds;
                            self.seconds = now;
                            match self.part(&mut task, Step::Over(end))? {
                                Step::Over(end) => self.over(memories, disk, process, task, (end, now))?,
                                Step::Traced(stop) => self.trace_halt(task, stop),
                                Step::Suspend => self.tasks.put(task, Run::Suspended),
                                Step::Again | Step::Wait(_) | Step::Block(_) | Step::Left(_) | Step::Halt(_) => return Err(state("終わりを待たせた結果が終わりでも停止でもない")),
                            }
                        }
                        Step::Wait(_) | Step::Suspend | Step::Halt(_) | Step::Traced(_) | Step::Left(_) => return Err(state("続けた呼び出しが子を待ったか、止まったか、終わった")),
                    },
                    Some((_, Run::Suspended)) | None => return Err(state("進められないプロセスを選んだ")),
                }
            }
            if !moved {
                let alarm = ringing(host, &disk.files).into_iter().chain(self.rings.alarm(crate::calls::instants(host.now().nanos(), host.wall()))).min();
                // (ホストの相手がいれば、呼ぶ側が答えるまで進めないことがある)
                // (外との接続は、時刻を待つ呼び出しがあっても、呼ぶ側が内容を運ばないと進まない)
                if options.yields && (self.starved(input, alarm)? || (disk.files.hosting() && self.answerable(alarm)) || (disk.files.networking() && self.tasks.blocked())) {
                    return Ok(Progress::Waiting);
                }
                if options.yields && let Some(until) = self.dozing(disk, alarm) {
                    return Ok(Progress::Dozing(until));
                }
                if !self.idle(host, input, alarm)? {
                    break;
                }
                // (待っていた間は、どれも動いていない)
                self.load.advance(Passed { now: host.now().nanos(), active: 0 });
            }
        }
        // 始めのプロセスが終わった後に残るのは、誰にも起こされないプロセス (待ち受けるだけの常駐など) で、
        // もう何も書かないので、結果は始めのプロセスの終わり方。
        if let Some(end) = self.ended.take() {
            return Ok(Progress::Over(end));
        }
        // (止まったプロセスを続けるものは、もう居ない)
        if let Some(signal) = self.tasks.halted() {
            return Err(End::Unsupported(Unsupported::Stop(signal)));
        }
        if let Some(pending) = self.tasks.pending() {
            return Err(End::Unsupported(Unsupported::Use { call: pending.request.number, case: pending.waits.case }));
        }
        if self.tasks.alive().is_some() {
            return Err(state("全てのプロセスが待っている"));
        }
        Err(state("始めのプロセスの終わり方が無い"))
    }

    /// ホストの相手が答えれば進めうるか: 途中で待つ呼び出しがあり、時刻を待つものは無い。
    pub(super) fn answerable(&self, alarm: Option<Instant>) -> bool {
        matches!(self.tasks.awaited(alarm), Idle::Input(None) | Idle::Never) && self.tasks.blocked()
    }

    /// ホストの相手がいて、途中で待つ呼び出しがあり、それらが時刻を待つなら、一番早い時刻。
    pub(super) fn dozing<S: Store>(&self, disk: &Disk<S>, alarm: Option<Instant>) -> Option<Instant> {
        match self.tasks.awaited(alarm) {
            Idle::Until(until) if disk.files.hosting() && self.tasks.blocked() => Some(until),
            Idle::Until(_) | Idle::Input(_) | Idle::Never => None,
        }
    }

    /// どのプロセスも進めず、時刻を待つものも無く、待つ入力がまだ届いていないか。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければ `End::Host`
    /// - 後: 呼ぶ側が入力を用意するまで進めなければ真
    pub(super) fn starved<I: Input>(&self, input: &mut I, alarm: Option<Instant>) -> Result<bool, End> {
        Ok(match self.tasks.awaited(alarm) {
            Idle::Input(None) => input.wait(Some(Span::from_nanos(0))).map_err(End::Host)? == crate::input::Arrival::Nothing,
            Idle::Input(Some(_)) | Idle::Until(_) | Idle::Never => false,
        })
    }

    /// どのプロセスも進めないとき、待っている時刻か入力まで待つ。どちらも待っていなければ偽。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければ `End::Host`
    /// - 後: 一番早い時刻になったか、入力を待つものがあれば届いた @test(processes_behave_like_linux) @test(polling_waits_for_the_input)
    pub(super) fn idle<H: Clock, I: Input>(&self, host: &mut H, input: &mut I, alarm: Option<Instant>) -> Result<bool, End> {
        match self.tasks.awaited(alarm) {
            Idle::Input(until) => {
                let limit = until.map(|until| Span::from_nanos(until.nanos().saturating_sub(host.now().nanos())));
                input.wait(limit).map_err(End::Host)?;
            }
            Idle::Until(until) => host.sleep_until(until),
            Idle::Never => return Ok(false),
        }
        Ok(true)
    }

    /// 実行するファイルを入れ替える。
    ///
    /// # 契約
    /// - 拒む: 新しい空間を作れなければ `End`
    /// - 後: 前の空間は無く、新しい空間のスレッドが入口から始まるのを待っている @test(running_programs_match_linux)
    /// - 失敗: 変えうる input, self, task — 前の空間を放した後で止まる
    /// - 順序: 前の空間を放してから新しい空間を作る (同時に置くバイト数を増やさない)
    pub(super) fn replace<I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, (input, disk): (&mut I, &mut Disk<S>), loaded: Loaded, options: Options) -> Result<Step, End> {
        let Loaded { program, path, arguments, environment } = loaded;
        // (他のスレッドは終わり、呼んだスレッドが長の番号になる)
        // (execve で終わる他のスレッドの終わりの知らせは、扱わない使い方)
        self.refuse_silent_exits(task.process.number())?;
        self.mourn_siblings(task, &End::Exited(0))?;
        self.dismiss(memories, task)?;
        let number = task.process.number();
        disk.files.end_threads(sake_files::Process(number)).map_err(broken)?;
        disk.renew_address_space(number).map_err(broken)?;
        if self.running == task.thread {
            self.running = number;
        }
        let former = task.thread;
        task.thread = number;
        let threads = Renumbering { from: former, to: number };
        self.ipc.renumber(threads);
        disk.hosts.renumber(threads);
        disk.times.renumber(threads);
        disk.cgroups.renumber(threads);
        self.pids.renumber(threads);
        disk.settle_cgroup(number).map_err(broken)?;
        disk.settle_pid(number, &self.pids).map_err(broken)?;
        // (`execve` したスレッドは、子の時刻の名前空間に移る)
        disk.times.execute(number);
        disk.settle_time(number).map_err(broken)?;
        disk.settle_host(number).map_err(broken)?;
        disk.settle_ipc(number, &self.ipc).map_err(broken)?;
        task.signals.defer(None);
        let arguments: Vec<_> = arguments.iter().map(CString::as_c_str).collect();
        let environment: Vec<_> = environment.iter().map(CString::as_c_str).collect();
        let contents = Contents { path: &path, arguments: &arguments, environment: &environment, identity: exec_identity(disk, task)? };
        let serial = self.serial()?;
        task.placed = place(memories, input, &self.machine, program, contents, (options, serial, &task.process.limits))?;
        // (上限に収まらないプログラムは、始まる前に SIGSEGV で終わる)
        if !memories.of(task.placed.process)?.within_limits() {
            return Ok(Step::Over(End::Signaled(Signal::SEGMENTATION)));
        }
        match self.trace_executed(task, (former, self.pids.view(task.thread).shown(task.thread)))? {
            Some(stop) => Self::trace_stop(task, stop),
            None => Ok(Step::Again),
        }
    }
}

/// 新しいプログラムのスタックに書く識別。利用者とグループは、そのプロセスの名前空間の番号。
fn exec_identity<C, S: Store>(disk: &mut Disk<S>, task: &Task<C>) -> Result<Identity, End> {
    let living = task.process.identity(&task.own);
    disk.users.execute(living.process, living.user);
    disk.settle_user(living.process).map_err(broken)?;
    let view = disk.users.view(living.process);
    Ok(Identity { user: view.users.seen(living.user), group: view.groups.seen(living.group), process: living.process, parent: living.parent, process_group: living.process_group, session: living.session })
}
