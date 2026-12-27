//! スレッドの順番: 一つが決まった数の命令を実行するか、進めなくなると次に回す。

use kome::ThreadId;
use sake_files::store::Store;
use sake_files::Files;
use sake_guestmem::region::Region;
use sake_mac_core::libsystem::PAGE;
use sake_mac_core::threads::QUANTUM;
use sake_mem::guest::len64;
use sake_x64::{Cpu, Reg};

use super::{Process, Progress};
use crate::calls::{Local, Outcome as Called, Pending, Spawned};
use crate::dynamic::LIBRARY;
use crate::end::{End, state};

/// システムコールの後の進み方。
pub(super) enum Step {
    /// 実行は続く。
    Progress(Progress),
    /// プロセスが終わる。
    End(End),
}

/// 順番を待つスレッド。kome では実行待ち。
pub(super) struct Parked {
    thread: ThreadId,
    cpu: Cpu,
    local: Local,
    pending: Pending,
    errno: [u8; 4],
}

/// 今のスレッドの順番。
#[derive(Default)]
pub(super) struct Turns {
    /// 次に回る順の、他のスレッド。
    others: std::collections::VecDeque<Parked>,
    /// 今のスレッドが続けて実行できる残りの命令の数。
    left: u64,
    /// 進めないスレッドが続いた数。
    stalled: usize,
}

impl Turns {
    /// `left` のうち、今のスレッドに続けて実行させる数。
    pub(super) fn sliced(&mut self, left: u64) -> u64 {
        if self.others.is_empty() {
            return left;
        }
        if self.left == 0 {
            self.left = QUANTUM;
        }
        left.min(self.left)
    }

    /// 実行した `steps` を数え、順番を使い切ったか。
    pub(super) fn used(&mut self, steps: u64) -> bool {
        self.left = self.left.saturating_sub(steps);
        !self.others.is_empty() && self.left == 0
    }

    /// 進んだ。
    pub(super) const fn moved(&mut self) {
        self.stalled = 0;
    }
}

impl Process {
    /// システムコールの結果に合わせて、今のスレッドを戻すか、順番を回すか、終わらせる。`over` は順番を使い切ったか。
    pub(super) fn called<R: Region, S: Store>(&mut self, spaces: &mut super::Spaces<R>, files: &mut Files<S>, called: Called, over: bool) -> Result<Step, End> {
        if !matches!(called, Called::Wait | Called::Blocked) {
            self.turns.moved();
        }
        let progress = match called {
            Called::Continue => {
                self.resume(spaces)?;
                if over {
                    self.rotate(spaces, files)?;
                }
                Progress::Ran
            }
            Called::Spawn(spawned) => {
                self.spawn(spaces, spawned)?;
                self.resume(spaces)?
            }
            Called::Yield => {
                self.resume(spaces)?;
                self.rotate(spaces, files)?;
                Progress::Ran
            }
            Called::Over => self.retire(spaces, files)?,
            Called::Wait | Called::Blocked => self.stall(spaces, files)?,
            Called::Exit(code) => return Ok(Step::End(End::Exited(code))),
            Called::Signaled(signal) => return Ok(Step::End(End::Signaled(signal))),
        };
        Ok(Step::Progress(progress))
    }

    /// 作るスレッドを順番の最後に足す。
    pub(super) fn spawn<R: Region>(&mut self, spaces: &mut super::Spaces<R>, spawned: Spawned) -> Result<(), End> {
        let thread = spaces.of(self.process).thread()?;
        let mut cpu = Cpu::new(spawned.entry);
        cpu.flags = self.cpu.flags;
        // (呼び出しの時の RSP は 16 の倍数)
        cpu.set_reg(Reg::Rsp, spawned.top.wrapping_sub(16));
        cpu.set_reg(Reg::Rdi, spawned.argument);
        cpu.set_reg(Reg::Rsi, spawned.start);
        self.turns.others.push_back(Parked { thread, cpu, local: Local::of(spawned.id), pending: Pending::default(), errno: [0; 4] });
        Ok(())
    }

    /// 次のスレッドに回し、今のスレッドは最後に並ぶ。今のスレッドは kome で実行待ちであること。
    pub(super) fn rotate<R: Region, S: Store>(&mut self, spaces: &mut super::Spaces<R>, files: &mut Files<S>) -> Result<(), End> {
        let Some(mut next) = self.turns.others.pop_front() else { return Ok(()) };
        self.exchange(spaces, files, &mut next)?;
        self.turns.others.push_back(next);
        self.turns.left = 0;
        Ok(())
    }

    /// 今のスレッドを終わらせ、次に回す。
    pub(super) fn retire<R: Region, S: Store>(&mut self, spaces: &mut super::Spaces<R>, files: &mut Files<S>) -> Result<Progress, End> {
        let mut next = self.turns.others.pop_front().ok_or_else(|| state("最後のスレッドが終わった"))?;
        self.exchange(spaces, files, &mut next)?;
        spaces.of(self.process).end_thread(next.thread)?;
        self.turns.left = 0;
        Ok(Progress::Ran)
    }

    /// 今のスレッドが進めないので次に回す。どれも進めなければ、外を待つ。
    pub(super) fn stall<R: Region, S: Store>(&mut self, spaces: &mut super::Spaces<R>, files: &mut Files<S>) -> Result<Progress, End> {
        // (SYSCALL の 2 バイトを戻し、次に同じ呼び出しを行う)
        self.cpu.rip = self.cpu.rip.wrapping_sub(2);
        self.resume(spaces)?;
        self.turns.stalled = self.turns.stalled.saturating_add(1);
        if self.turns.stalled > self.turns.others.len() {
            self.turns.stalled = 0;
            self.rotate(spaces, files)?;
            return Ok(Progress::Waiting);
        }
        self.rotate(spaces, files)?;
        Ok(Progress::Ran)
    }

    /// 今のスレッドの状態を `other` と入れ替える。`errno` は libSystem の一つの語なので、中身を移す。
    fn exchange<R: Region, S: Store>(&mut self, spaces: &mut super::Spaces<R>, files: &mut Files<S>, other: &mut Parked) -> Result<(), End> {
        let at = LIBRARY.saturating_add(len64(PAGE));
        let mut held = [0; 4];
        let mut memory = self.memory(spaces);
        if memory.copy_in(files, at, &mut held)? < held.len() || memory.copy_out(files, at, &other.errno)? < other.errno.len() {
            return Err(state("errno の語に触れない"));
        }
        other.errno = held;
        std::mem::swap(&mut self.thread, &mut other.thread);
        std::mem::swap(&mut self.cpu, &mut other.cpu);
        std::mem::swap(&mut self.libc.local, &mut other.local);
        std::mem::swap(&mut self.pending, &mut other.pending);
        Ok(())
    }
}
