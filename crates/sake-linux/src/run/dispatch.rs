//! システムコールとスケジューラの呼び出し。

use crate::thread::Departure;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::Told;
use crate::calls::timer::{moment, ringing};
use crate::calls::{self, Kind, Interruption, Request, Service, Sharing};
use crate::disk::Disk;
use sake_linux_core::system::Passed;
use crate::groups;
use crate::end::{End, Unsupported, state};
use crate::input::Input;
use crate::machine::Machine;
use crate::mman::Waits;
use crate::errno::Errno;
use super::joining;
use super::options::{Options, clocks, Memories, Step};
use crate::run::table::{Pending, Task};
use super::{Processes, failure, broken};

impl<M: Machine> Processes<M> {
    /// `task` のシステムコール `request` を処理する。`resumed` は、待っていた呼び出しを続けるときの、待った理由。
    ///
    /// # 契約
    /// - 拒む: 扱わない使い方、ホストか kome の失敗なら `End`
    /// - 後: 呼び出しの結果に従う、次の一歩 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, task, host, input, disk — 途中まで処理して止まる (実行は終わる)
    pub(super) fn call<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, host: &mut H, input: &mut I, disk: &mut Disk<S>, (options, request, resumed): (Options, Request, Option<Waits>)) -> Result<Step, End> {
        // (seccomp の縛りは、呼び出しを始めるときに一度だけ調べる。番号は restart_syscall に置き替える前のもの)
        if resumed.is_none() && let Some(step) = Self::confined(memories, task, &request)? {
            return Ok(step);
        }
        // (追われて中断した時間の待ちは、restart_syscall で元の呼び出しを続ける)
        let (request, resumed) = match (request.number, task.own.resumable) {
            (number, Some((original, waits))) if number == M::RESTART_CALL => (original, Some(waits)),
            _ => (request, resumed),
        };
        if let Some(form) = M::returning(request.number) {
            return Self::returns(memories, task, form);
        }
        // (呼んでいるプロセスは、表から外れている。残っているシグナルがあれば、ホストでは待たずに中断を調べる)
        // (タイマーが掛かっていれば、待つ呼び出しは SIGALRM で中断できるように外で待つ)
        let others = self.tasks.alive().is_some() || task.signals.any_pending(&task.process.handlers) || task.process.timer.deadline().is_some() || ringing(host, &disk.files).is_some() || options.yields;
        // (呼び出しの中でホストの時刻を待つのは、他に進むプロセスの無いときだけ。その前までは、呼んだプロセスも動いていた)
        let (now, active) = (host.now().nanos(), self.active().saturating_add(1));
        self.seconds = calls::since_1970(host.wall()).seconds;
        self.load.advance(Passed { now, active });
        // (記述子のタイマーは、呼び出しの見る前に時刻を数える)
        disk.files.pass_alarms(moment(host));
        // (シグナルの口が読めるかは、呼んだスレッドに残るシグナルで決まる)
        disk.files.notice_signals(task.signals.raised(&task.process.handlers));
        disk.files.enter_thread(task.thread);
        // (sendfile の写す元が OS の層の作るファイルなら、先に内容を作る)
        if let Some(source) = calls::sent_from(M::ABI, &request)
            && let Some((told @ (Told::Mounts(..) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::LocalSockets | Told::IdMap(..) | Told::Fixed(_)), at)) = disk.files.told_read(source)
            && (at == 0 || disk.files.kept(source).is_none())
            && let Some(text) = self.text(memories, task, disk, told, clocks(host))?
        {
            disk.files.keep(source, text).map_err(broken)?;
        }
        // (後ろのグループの端末の読み書きの判断に要る)
        task.process.orphaned = disk.files.controlling_terminal().is_some() && groups::orphaned(&self.members_alive(Some(task.process.member())), task.process.member().group);
        let mut memory = memories.of(task.placed.process)?;
        let sole = self.tasks.population(task.process.number()) == 0;
        self.recount(task);
        let user = task.own.user();
        let outcome = match M::own_call(&mut task.placed.cpu, &mut memory, &request) {
            Ok(None) => Service { abi: M::ABI, memory, host, input, disk, number: task.thread, thread: &mut task.own, process: &mut task.process, signals: &mut task.signals, resumed, space: task.placed.process, futexes: &mut self.futexes, ipc: &mut self.ipc, pages: &mut self.pages, notify: &mut self.notify, rings: &mut self.rings, others, sole, renamed: &mut None }.call(&request)?,
            Ok(Some(value)) => calls::Outcome::Answer(value),
            Err(failure) => calls::settle(request.number, Err(failure))?,
        };
        self.deliver_raised(Some(task), disk);
        self.switched(task, user);
        // (呼び出しが記述子を閉じるか名前空間を移ると、使われなくなる名前空間がある)
        self.reap_namespaces(memories, disk)?;
        if !others {
            self.load.advance(Passed { now: host.now().nanos(), active: 0 });
        }
        let end = match outcome {
            calls::Outcome::Answer(value) => return Self::answer(memories, task, value),
            calls::Outcome::Exit(code) => {
                Self::leaving_call(task)?;
                End::Exited(code)
            }
            calls::Outcome::Killed(signal) => End::Signaled(signal),
            calls::Outcome::Execute(loaded) => {
                return self.replace(memories, task, (input, disk), *loaded, options);
            }
            calls::Outcome::Spawn(spawn) => {
                let child = match self.spawn(memories, task, disk, spawn, host.now().nanos())? {
                    Ok(child) => child,
                    // (作れなければ、何も作らずに断る)
                    Err(refused) => {
                        let calls::Outcome::Answer(value) = calls::settle(request.number, Err(refused))? else { return Err(state("作れない理由が答えでない")) };
                        return Self::answer(memories, task, value);
                    }
                };
                if task.own.trace.is_some() {
                    return Self::follow(task, spawn, child);
                }
                M::answer(&mut task.placed.cpu, child.into());
                M::returned(&mut task.placed.cpu);
                return match spawn.kind {
                    Kind::Thread | Kind::Process { sharing: Sharing::Copy, .. } => Self::resume(memories, task),
                    Kind::Process { sharing: Sharing::CopyAndWait | Sharing::Borrow, .. } => Ok(Step::Suspend),
                };
            }
            calls::Outcome::Left(code) => {
                Self::leaving_call(task)?;
                return Ok(Step::Left(Departure::Exited(code)));
            }
            calls::Outcome::Await(wanted) => {
                return match self.collect(memories, task, disk, wanted)? {
                    Some(value) => Self::answer(memories, task, value),
                    None => match task.signals.interrupting(&task.process.handlers) {
                        Some(restarts) => Self::interrupted(memories, task, restarts, Interruption::Restartable),
                        None => Ok(Step::Wait(wanted)),
                    },
                };
            }
            calls::Outcome::Refusing { errno, at } => {
                let value = if Self::informed(memories, task, at, None)? { failure(errno) } else { failure(Errno::BadAddress) };
                return Self::answer(memories, task, value);
            }
            calls::Outcome::Jobs(wanted) => match self.jobs(task, disk, wanted) {
                Ok(value) => return Self::answer(memories, task, value),
                Err(case) => End::Unsupported(Unsupported::Use { call: request.number, case }),
            },
            calls::Outcome::Join { fd, flags } => {
                let now = self.seconds;
                let value = self.join_namespaces(task, disk, joining::Joining { fd, flags, alone: sole }, now)?;
                return Self::answer(memories, task, value);
            }
            calls::Outcome::OpenProcess { process, nonblocking } => {
                let value = self.open_process(task, disk, (process, nonblocking))?;
                return Self::answer(memories, task, value);
            }
            calls::Outcome::Send(sending) => match self.send(task, sending) {
                Ok(value) => return Self::answer(memories, task, value),
                Err(case) => End::Unsupported(Unsupported::Use { call: request.number, case }),
            },
            calls::Outcome::Confine(confining) => {
                let value = self.confine(task, confining);
                return Self::answer(memories, task, value);
            }
            calls::Outcome::Trace(asked) => match self.ptrace(memories, task, asked, &disk.users)? {
                Ok(value) => return Self::answer(memories, task, value),
                Err(case) => End::Unsupported(Unsupported::Use { call: request.number, case }),
            },
            calls::Outcome::Peer(moving) => match self.move_memory(memories, task, &moving, &disk.users)? {
                Ok(value) => return Self::answer(memories, task, value),
                Err(case) => End::Unsupported(Unsupported::Use { call: request.number, case }),
            },
            calls::Outcome::Renamed { renaming, value } => return self.renamed(memories, task, (&renaming, value)),
            calls::Outcome::Told(read) => {
                let clocks = clocks(host);
                let value = self.tell(memories, task, disk, read, clocks)?;
                return Self::answer(memories, task, value);
            }
            calls::Outcome::System(at) => {
                let value = self.system(memories, task, disk, host.now().nanos(), at)?;
                return Self::answer(memories, task, value);
            }
            calls::Outcome::Schedule(wanted) => {
                let value = self.scheduler(memories, task, disk, (wanted, request.number))?;
                return Self::answer(memories, task, value);
            }
            calls::Outcome::Block(waits) => {
                let Some(restarts) = task.signals.interrupting(&task.process.handlers) else { return Ok(Step::Block(Pending { request, waits })) };
                let memory = memories.of(task.placed.process)?;
                let otherwise = Service { abi: M::ABI, memory, host, input, disk, number: task.thread, thread: &mut task.own, process: &mut task.process, signals: &mut task.signals, resumed: Some(waits), space: task.placed.process, futexes: &mut self.futexes, ipc: &mut self.ipc, pages: &mut self.pages, notify: &mut self.notify, rings: &mut self.rings, others, sole, renamed: &mut None }.interrupted(&request)?;
                if task.own.trace.is_some() && otherwise == Interruption::Sleeping {
                    task.own.resumable = Some((request, waits));
                }
                return Self::interrupted(memories, task, restarts, otherwise);
            }
        };
        Ok(Step::Over(end))
    }
}
