//! システムコールとスケジューラの呼び出し。

use crate::thread::Departure;
use sake_core::host::{Clock, Console, Control};
use sake_mem::guest::len64;
use sake_files::store::Store;
use sake_files::Told;
use crate::abi::Abi;
use crate::calls::timer::{moment, ringing};
use crate::calls::{self, Kind, Interruption, Request, SchedulerCall, Service, Sharing};
use crate::disk::Disk;
use sake_linux_core::system::Passed;
use crate::groups;
use sake_linux_core::affinity;
use sake_linux_core::{ioprio::{self, IoPriority}, priority::{self, Niceness, Which}};
use crate::end::{End, Unsupported, state};
use crate::input::Input;
use crate::machine::Machine;
use crate::mman::Waits;
use crate::errno::Errno;
use super::joining;
use super::options::{Options, clocks, Memories, Step};
use crate::run::table::{Pending, Task};
use super::scheduling::{Asked, Setting, named_user, PRIO_USER, IOPRIO_WHO_USER};
use super::{Processes, confined::Admitted, failure, broken};

impl<M: Machine> Processes<M> {
    /// `task` のシステムコール `request` を処理する。`resumed` は、待っていた呼び出しを続けるときの、待った理由。
    ///
    /// # 契約
    /// - 拒む: 扱わない使い方、ホストか kome の失敗なら `End`
    /// - 後: 呼び出しの結果に従う、次の一歩 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, task, host, input, disk — 途中まで処理して止まる (実行は終わる)
    pub(super) fn call<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, host: &mut H, input: &mut I, disk: &mut Disk<S>, (options, request, resumed): (Options, Request, Option<Waits>)) -> Result<Step, End> {
        let resumed = match self.admitted(memories, task, disk, (request, resumed))? {
            Admitted::Goes(goes) => goes,
            Admitted::Stops(step) => return Ok(step),
        };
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
        disk.files.pass_alarms(|| moment(host));
        // (シグナルの口が読めるかは、呼んだスレッドに残るシグナルで決まる)
        disk.files.notice_signals(task.signals.raised(&task.process.handlers));
        disk.files.enter_thread(task.thread);
        // (sendfile の写す元が OS の層の作るファイルなら、先に内容を作る)
        if let Some(source) = calls::sent_from(M::ABI, &request)
            && let Some((told @ (Told::Mounts(..) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::Listed(_) | Told::Paging | Told::Locks | Told::LocalSockets | Told::IdMap(..) | Told::TimeOffsets(_) | Told::Fixed(_)), at)) = disk.files.told_read(source)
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
            Ok(None) => Service { abi: M::ABI, memory, host, input, disk, number: task.thread, thread: &mut task.own, process: &mut task.process, signals: &mut task.signals, resumed, space: task.placed.process, futexes: &mut self.futexes, ipc: &mut self.ipc, pids: &mut self.pids, pages: &mut self.pages, notify: &mut self.notify, rings: &mut self.rings, listeners: &mut self.listeners, others, sole, renamed: &mut None }.call(&request)?,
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
                // (呼んだスレッドの見る子の番号)
                let seen = self.pids.view(task.thread).shown(child).number();
                if task.own.trace.is_some() {
                    return Self::follow(task, spawn, (child, seen));
                }
                M::answer(&mut task.placed.cpu, seen.into());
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
            calls::Outcome::Inject(injecting) => {
                let value = self.inject(disk, injecting)?;
                return Self::answer(memories, task, value);
            }
            calls::Outcome::Confine(confining) => {
                let value = self.confine(task, disk, confining)?;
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
            calls::Outcome::Remote(access) => {
                let value = self.access_memory(memories, task, disk, &access)?;
                return Self::answer(memories, task, value);
            }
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
                let otherwise = Service { abi: M::ABI, memory, host, input, disk, number: task.thread, thread: &mut task.own, process: &mut task.process, signals: &mut task.signals, resumed: Some(waits), space: task.placed.process, futexes: &mut self.futexes, ipc: &mut self.ipc, pids: &mut self.pids, pages: &mut self.pages, notify: &mut self.notify, rings: &mut self.rings, listeners: &mut self.listeners, others, sole, renamed: &mut None }.interrupted(&request)?;
                if task.own.trace.is_some() && otherwise == Interruption::Sleeping {
                    task.own.resumable = Some((request, waits));
                }
                return Self::interrupted(memories, task, restarts, otherwise);
            }
        };
        Ok(Step::Over(end))
    }

    /// `task` の順番と CPU の呼び出しを行い、戻す答えを返す。
    ///
    /// # 契約
    /// - 後: 実行の外のプロセス (番号 1 と始めの親) も指せる @test(processes_behave_like_linux)
    /// - 後: nice 値は写したプロセスと実行し直したプロセスに引き継ぎ、大きいほど順番が短い @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, task — 結果を一部書いた後で断る
    pub(super) fn scheduler<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &Disk<S>, (wanted, call): (SchedulerCall, u32)) -> Result<u64, End> {
        let caller = task.process.holder(task.thread, &task.own);
        Ok(match wanted {
            SchedulerCall::Priority { which, who } => match Which::numbered(priority::Named { which, who: named_user(disk, task.process.number(), which == PRIO_USER, who) }, &caller) {
                Ok(which) => match priority::strongest(&self.holders(task), which) {
                    Ok(value) => value,
                    Err(errno) => failure(errno),
                },
                Err(errno) => failure(errno),
            },
            SchedulerCall::SetPriority { which, who, value } => match Which::numbered(priority::Named { which, who: named_user(disk, task.process.number(), which == PRIO_USER, who) }, &caller) {
                Ok(which) => {
                    let niceness = Niceness::clamped(value);
                    let (changed, answer) = priority::change(&self.holders(task), caller.user, which, niceness);
                    for thread in changed {
                        if let Some((held, _)) = self.standing(task, thread) {
                            *held = niceness;
                        }
                    }
                    match answer {
                        Ok(()) => 0,
                        Err(errno) => failure(errno),
                    }
                }
                Err(errno) => failure(errno),
            },
            SchedulerCall::IoPriority { which, who } => match ioprio::whom(priority::Named { which, who: named_user(disk, task.process.number(), which == IOPRIO_WHO_USER, who) }, &caller).and_then(|which| ioprio::reported(&self.holders(task), which)) {
                Ok(value) => value.into(),
                Err(errno) => failure(errno),
            },
            // (値を確かめてから、相手を探す)
            SchedulerCall::SetIoPriority { which, who, value } => match IoPriority::parsed(value, caller.user == 0).and_then(|wanted| Ok((wanted, ioprio::whom(priority::Named { which, who: named_user(disk, task.process.number(), which == IOPRIO_WHO_USER, who) }, &caller)?))) {
                Ok((wanted, which)) => {
                    let (changed, answer) = ioprio::assigned(&self.holders(task), caller.user, which);
                    for thread in changed {
                        if let Some((_, held)) = self.standing(task, thread) {
                            *held = wanted;
                        }
                    }
                    match answer {
                        Ok(()) => 0,
                        Err(errno) => failure(errno),
                    }
                }
                Err(errno) => failure(errno),
            },
            SchedulerCall::Policy { query, first, second, third } => self.scheduling_policy(memories, task, Asked { query, first, second, third, call })?,
            SchedulerCall::Attributes(wanted) => self.scheduling_attributes(memories, task, wanted)?,
            SchedulerCall::SetAttributes { process, at, flags } => self.set_attributes(memories, task, Setting { process, at, flags, call })?,
            // (持ち分を使い切ったことにして、待っている相手に順番を譲る)
            SchedulerCall::Yield => {
                self.used = u64::MAX;
                0
            }
            SchedulerCall::Affinity { process, length, at } => {
                let wide = match M::ABI {
                    Abi::I386 => false,
                    Abi::Arm64 | Abi::X64 => true,
                };
                match affinity::told(length, wide) {
                    Ok(mask) => {
                        if process != 0 && self.holders(task).iter().all(|holder| holder.process != process) {
                            failure(Errno::NoProcess)
                        } else {
                            let mut memory = memories.of(task.placed.process)?;
                            if M::ABI.reaches(at, len64(mask.len())) && memory.copy_out(at, mask)? == mask.len() { len64(mask.len()) } else { failure(Errno::BadAddress) }
                        }
                    }
                    Err(errno) => failure(errno),
                }
            }
            SchedulerCall::SetAffinity { process, length, at } => {
                // (CPU の集まりは 8 バイトまでを読む)
                let mut mask = [0; 8];
                let length = match usize::try_from(length) {
                    Ok(length) => length.min(mask.len()),
                    // (番地の幅に収まらない長さは、CPU の集まりより長い)
                    Err(std::num::TryFromIntError { .. }) => mask.len(),
                };
                let read = mask.get_mut(..length).ok_or(state("CPU の集まりの長さ"))?;
                let mut memory = memories.of(task.placed.process)?;
                if !M::ABI.reaches(at, len64(length)) || memory.copy_in(at, read)? != length {
                    return Ok(failure(Errno::BadAddress));
                }
                let holders = self.holders(task);
                let target = holders.iter().find(|holder| holder.process == if process == 0 { caller.process } else { process });
                match target {
                    None => failure(Errno::NoProcess),
                    Some(holder) if caller.user != 0 && caller.user != holder.user => failure(Errno::NotPermitted),
                    Some(_) => match affinity::accepted(&mask) {
                        Ok(()) => 0,
                        Err(errno) => failure(errno),
                    },
                }
            }
        })
    }
}
