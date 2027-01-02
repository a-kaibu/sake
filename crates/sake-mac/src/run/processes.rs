//! プロセスの順番と、子を作ることと、終わった子の後始末。

use std::collections::VecDeque;

use kome::AddrWidth;
use sake_core::host::Clock;
use sake_files::store::Store;
use sake_files::{Files, Onto};
use sake_guestmem::region::Region;
use sake_mac_core::handling::{IGNORE, Number};
use sake_mac_core::spawn::{Status, flag};
use sake_num::{Absent, OrAbsent as _};
use sake_mac_core::stdio::{Function, Spawning};
use sake_mac_core::usage::Usage;
use sake_x64::Reg;

use super::threads::Turns;
use super::{Options, Process, Progress, Spaces};
use crate::calls::{BOOTED, Launch, Pending};
use crate::end::{Case, End, Unsupported, state};
use crate::stack::Contents;

/// `SIGCHLD`
const CHILD_ENDED: i32 = 20;
/// 親の居ないプロセスを引き取るプロセス (launchd)。
const ADOPTER: u32 = 1;

/// 今のプロセスの他のプロセスと、順番。
#[derive(Default)]
pub(super) struct Family {
    /// 次に回る順の、他のプロセス。
    pub(super) others: VecDeque<Process>,
    /// 使った一番大きいプロセスの番号。
    last: u32,
    /// 進めないプロセスが続いた数。
    pub(super) stalled: usize,
    /// 始めのプロセスの終わり方 (子が残っていれば、全て終わってから返す)。
    first: Option<End>,
}

/// 子が始められない形。
fn unmeasured() -> End {
    End::Unsupported(Unsupported::Use(Function::Spawning(Spawning::SpawnPath).number(), Case::Spawn))
}

/// 親に知らせる終わり方。他の終わり方は、全ての実行を止める。
const fn status(end: End) -> Option<Status> {
    match end {
        End::Exited(code) => Some(Status::Exited(code)),
        End::Signaled(signal) => Some(Status::Signaled(signal.number())),
        End::Refused(_) | End::ArgumentsTooLong | End::Unsupported(_) | End::Aborted(_) | End::Host(_) => None,
    }
}

impl Process {
    /// 今のプロセスを `next` に替える。順番と、実行した数と、標準入出力のパイプは実行全体のもの。
    const fn exchange_process(&mut self, next: &mut Process) {
        std::mem::swap(self, next);
        std::mem::swap(&mut self.family, &mut next.family);
        std::mem::swap(&mut self.steps, &mut next.steps);
        std::mem::swap(&mut self.pipe, &mut next.pipe);
    }

    /// 次のプロセスに回し、今のプロセスは最後に並ぶ。
    pub(super) fn yield_process<S: Store>(&mut self, files: &mut Files<S>) -> Result<(), End> {
        let Some(mut next) = self.family.others.pop_front() else { return Ok(()) };
        files.switch(sake_files::Process(next.pid))?;
        self.exchange_process(&mut next);
        self.family.others.push_back(next);
        Ok(())
    }

    /// 時間まで待つ全てのスレッドの一番早い期限と、標準入力か外との通信を待つスレッドがあるか。
    pub(super) fn nearest(&self) -> Option<(u64, bool)> {
        let mut earliest = self.turns.nearest();
        for process in &self.family.others {
            if let Some((at, waits)) = process.turns.nearest() {
                earliest = Some(match earliest {
                    Some((known, known_waits)) => (known.min(at), known_waits || waits),
                    None => (at, waits),
                });
            }
        }
        earliest
    }

    /// 他のプロセスの属する所を、今のプロセスに置く。
    pub(super) fn enroll(&mut self) {
        self.libc.kin.members = self.family.others.iter().map(|process| process.libc.kin.member(process.pid)).collect();
    }

    /// 次に作るプロセスの番号。
    fn number(&mut self) -> u32 {
        let number = self.family.last.max(self.pid).saturating_add(1);
        self.family.last = number;
        number
    }

    /// `posix_spawn` と `execvp` の頼んだ実行ファイルを始める。今のプロセスを置き換えたら `true`。
    pub(super) fn launch<R: Region, S: Store>(&mut self, spaces: &mut Spaces<R>, files: &mut Files<S>, options: Options) -> Result<bool, End> {
        let launch = self.libc.kin.launching.take().ok_or_else(|| state("作る子が無い"))?;
        if launch.replaces {
            self.replace(spaces, files, launch, options)?;
            return Ok(true);
        }
        let number = self.number();
        let child = sake_files::Process(number);
        files.fork(child)?;
        files.switch(child)?;
        let pid_at = launch.pid_at;
        let own_group = launch.attributes.flags & flag::SETPGROUP != 0;
        let defaults = if launch.attributes.flags & flag::SETSIGDEF == 0 { 0 } else { launch.attributes.defaults };
        let made = Process::started(spaces, files, launch, options);
        files.switch(sake_files::Process(self.pid))?;
        let mut made = made?;
        made.pid = number;
        made.libc.kin.parent = Some(self.pid);
        let parent = self.libc.kin.member(self.pid);
        made.libc.kin.group = if own_group { number } else { parent.group };
        made.libc.kin.session = parent.session;
        made.signals.actions = self.signals.actions.executed(defaults);
        made.signals.thread.mask = self.signals.thread.mask;
        self.libc.kin.children.add(number);
        if pid_at != 0 && self.memory(spaces).copy_out(files, pid_at, &number.to_le_bytes())? < 4 {
            return Err(unmeasured());
        }
        self.cpu.set_reg(Reg::Rax, 0);
        self.family.others.push_back(made);
        Ok(false)
    }

    /// 今のプロセスの像を `launch` の実行ファイルに替える。番号と親子と、止めるシグナルは残る。
    fn replace<R: Region, S: Store>(&mut self, spaces: &mut Spaces<R>, files: &mut Files<S>, launch: Launch, options: Options) -> Result<(), End> {
        if !self.turns.alone() {
            return Err(unmeasured());
        }
        self.observe(spaces)?;
        self.memory(spaces).leave(files)?;
        let mut made = Process::started(spaces, files, launch, options)?;
        spaces.of(self.process).finish()?;
        made.signals.actions = self.signals.actions.executed(0);
        made.signals.thread.mask = self.signals.thread.mask;
        made.signals.thread.pending = self.signals.thread.pending;
        made.libc.kin.parent = self.libc.kin.parent;
        made.libc.kin.children = std::mem::take(&mut self.libc.kin.children);
        made.libc.kin.account = self.libc.kin.account;
        made.libc.kin.group = self.libc.kin.group;
        made.libc.kin.session = self.libc.kin.session;
        made.pid = self.pid;
        made.steps = self.steps;
        made.pipe = self.pipe;
        made.family = std::mem::take(&mut self.family);
        *self = made;
        Ok(())
    }

    /// 今のプロセスを写した子を作り、順番の最後に足す。親には子の番号、子には 0 が返る。
    pub(super) fn fork<R: Region, S: Store>(&mut self, spaces: &mut Spaces<R>, files: &mut Files<S>) -> Result<(), End> {
        // (他のスレッドのある親の子と、写せない状態の親は確かめていない)
        let (true, Some(layout)) = (self.turns.alone(), self.layout.forked()) else { return Err(unmeasured()) };
        let libc = self.libc.forked();
        let number = self.number();
        files.fork(sake_files::Process(number))?;
        let process = spaces.fork(self.process, AddrWidth::Bits64, |_| false)?;
        let thread = spaces.of(process).thread()?;
        let mut cpu = self.cpu;
        cpu.set_reg(Reg::Rax, 0);
        let mut made = Process { process, layout, thread, cpu, steps: 0, pipe: self.pipe, libc, pending: Pending::default(), signals: self.signals.forked(), turns: Turns::default(), pid: number, family: Family::default() };
        made.libc.kin.parent = Some(self.pid);
        let parent = self.libc.kin.member(self.pid);
        (made.libc.kin.group, made.libc.kin.session) = (parent.group, parent.session);
        self.libc.kin.children.add(number);
        self.cpu.set_reg(Reg::Rax, number.into());
        self.family.others.push_back(made);
        Ok(())
    }

    /// 記述子の操作をして、子の実行ファイルを置く。`files` の今のプロセスは子。
    fn started<R: Region, S: Store>(spaces: &mut Spaces<R>, files: &mut Files<S>, launch: Launch, options: Options) -> Result<Process, End> {
        let Launch { replaces: _, pid_at: _, path, program, actions, attributes, arguments, environment } = launch;
        for duplicate in &actions.0 {
            files.duplicate_to(duplicate.from, Onto(duplicate.to)).map_err(|_| unmeasured())?;
        }
        if attributes.flags & flag::CLOEXEC_DEFAULT != 0 {
            files.keep_only(|fd| actions.puts(fd))?;
        }
        let code = files.code(&program)?;
        let arguments: Vec<&[u8]> = arguments.iter().map(Vec::as_slice).collect();
        let environment: Vec<&[u8]> = environment.iter().map(Vec::as_slice).collect();
        let contents = Contents { path: &path, arguments: &arguments, environment: &environment };
        let child = Process::load(spaces, files, &code, contents, options)?;
        files.run(program)?;
        Ok(child)
    }

    /// 今のプロセスが `end` で終わった。他のプロセスが残っていれば、次に回して親に知らせる。
    pub(super) fn leave<S: Store, H: Clock>(&mut self, files: &mut Files<S>, host: &mut H, end: End) -> Result<Progress, End> {
        let Some(status) = status(end) else { return Ok(Progress::Over(end)) };
        let Some(mut next) = self.family.others.pop_front() else { return Ok(Progress::Over(self.family.first.absent(Absent::Omitted, end))) };
        let (ended, parent) = (self.pid, self.libc.kin.parent);
        let used = self.libc.kin.account.whole();
        if parent.is_none() {
            self.family.first = Some(end);
        }
        files.set_now(crate::calls::stamp(host.wall()));
        files.exit(sake_files::Process(next.pid))?;
        self.exchange_process(&mut next);
        // (終わったプロセスの子は launchd の子になる)
        if self.libc.kin.parent == Some(ended) {
            self.libc.kin.parent = Some(ADOPTER);
        }
        for process in &mut self.family.others {
            if process.libc.kin.parent == Some(ended) {
                process.libc.kin.parent = Some(ADOPTER);
            }
        }
        let Some(parent) = parent else { return Ok(Progress::Ran) };
        if self.pid == parent {
            self.child_ended(ended, status, used)?;
        }
        for process in &mut self.family.others {
            if process.pid == parent {
                process.child_ended(ended, status, used)?;
            }
        }
        Ok(Progress::Ran)
    }

    /// 子 `child` が `status` で終わった。
    fn child_ended(&mut self, child: u32, status: Status, used: Usage) -> Result<(), End> {
        self.libc.kin.children.end(child, status, used);
        let number = Number::new(CHILD_ENDED).ok_or_else(|| state("SIGCHLD の番号"))?;
        // (ハンドラで受ける親が、待つ呼び出しの途中でどうなるかは確かめていない)
        if self.signals.actions.action(number).handler > IGNORE {
            return Err(unmeasured());
        }
        Ok(())
    }

    /// `nanosleep` などの期限を、順番を決める時刻 (起動からのナノ秒) にする。
    pub(super) fn wait_until(&self) -> Option<u64> {
        self.pending.until.map(|at| at.nanos().saturating_add(BOOTED))
    }
}
