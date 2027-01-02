//! スレッドの順番: 一つが決まった数の命令を実行するか、進めなくなると次に回す。

use kome::ThreadId;
use kome::Instant;
use sake_core::host::Clock;
use sake_files::store::Store;
use sake_files::Files;
use sake_guestmem::region::Region;
use sake_mac_core::handling::{self, Actions, Change, Number, deliver::Threaded};
use sake_mac_core::libsystem::PAGE;
use sake_mac_core::threads::QUANTUM;
use sake_mem::guest::len64;
use sake_x64::{Cpu, Reg};

use super::{Process, Progress};
use crate::calls::{BOOTED, Local, Outcome as Called, Pending, Spawned};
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
    pub(super) signals: Threaded,
    /// 作られた順 (始めのスレッドは 0)。
    born: u64,
    /// 標準入力か外との通信が届くのを待つ呼び出しで止まっている。
    pub(super) waits: bool,
    /// 時間まで待つ呼び出しの期限 (起動からのナノ秒)。
    until: Option<u64>,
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
    /// 今のスレッドの、作られた順。
    born: u64,
    /// 作ったスレッドの数。
    made: u64,
    /// 今のスレッドが、標準入力か外との通信を待っている。
    waits: bool,
    /// 今のスレッドが時間まで待つ期限。
    until: Option<u64>,
}

impl Turns {
    /// 今のスレッドの他にスレッドが居ないか。
    pub(super) fn alone(&self) -> bool {
        self.others.is_empty()
    }

    /// `left` のうち、今のスレッドに続けて実行させる数。
    pub(super) fn sliced(&mut self, left: u64, company: bool) -> u64 {
        if self.others.is_empty() && !company {
            return left;
        }
        if self.left == 0 {
            self.left = QUANTUM;
        }
        left.min(self.left)
    }

    /// 実行した `steps` を数え、順番を使い切ったか。
    pub(super) fn used(&mut self, steps: u64, company: bool) -> bool {
        self.left = self.left.saturating_sub(steps);
        (company || !self.others.is_empty()) && self.left == 0
    }

    /// 次に作るスレッドの番号。
    const fn make(&mut self) -> u64 {
        self.made = self.made.saturating_add(1);
        self.made
    }

    /// プロセスに届いた `number` を受ける、今のもの以外のスレッド。今のもの (`current`) が受けるか、どれも止めていれば
    /// `None`: どのスレッドも止めていれば今のものが持ち、解いたスレッドで配る。
    pub(super) fn receiver(&mut self, number: Number, current: &Threaded) -> Option<&mut Parked> {
        let mut oldest: Option<u64> = None;
        for thread in &self.others {
            if open(&thread.signals, number) && oldest.is_none_or(|born| thread.born < born) {
                oldest = Some(thread.born);
            }
        }
        let oldest = oldest?;
        if open(current, number) && self.born < oldest {
            return None;
        }
        self.others.iter_mut().find(|thread| thread.born == oldest)
    }

    /// `sigprocmask` の変更を他のスレッドにも行う。
    pub(super) fn mask_others(&mut self, how: i32, set: u32) {
        for thread in &mut self.others {
            if let Ok(mask) = handling::masked(thread.signals.mask, Change { how, set }) {
                thread.signals.mask = mask;
            }
        }
    }

    /// 捨てる動作になった番号の待ちを、他のスレッドでも捨てる。
    pub(super) fn forget_in_others(&mut self, actions: &Actions, number: Number) {
        for thread in &mut self.others {
            thread.signals.forget(actions, number);
        }
    }

    /// 進んだ。
    pub(super) const fn moved(&mut self) {
        self.stalled = 0;
    }

    /// 時間まで待つスレッドの一番早い期限と、標準入力か外との通信を待つスレッドがあるか。
    pub(super) fn nearest(&self) -> Option<(u64, bool)> {
        let mut earliest = self.until;
        let mut waits = self.waits;
        for thread in &self.others {
            if let Some(until) = thread.until
                && earliest.is_none_or(|at| until < at)
            {
                earliest = Some(until);
            }
            waits |= thread.waits;
        }
        earliest.map(|at| (at, waits))
    }
}

/// そのスレッドが `number` を止めていないか。
fn open(signals: &Threaded, number: Number) -> bool {
    signals.mask & number.bit() == 0
}

/// 入力を待つスレッドと時間を待つスレッドがあるときに、一度に眠る長さ (ナノ秒)。
const SLICE: u64 = 1_000_000;

impl Parked {
    /// `nanosleep` の途中か。
    pub(super) const fn sleeps(&self) -> bool {
        self.local.sleeps()
    }
}

impl Process {
    /// システムコールの結果に合わせて、今のスレッドを戻すか、順番を回すか、終わらせる。`over` は順番を使い切ったか。
    pub(super) fn called<R: Region, S: Store, H: Clock>(&mut self, spaces: &mut super::Spaces<R>, files: &mut Files<S>, host: &mut H, (called, over): (Called, bool), options: super::Options) -> Result<Step, End> {
        if !matches!(called, Called::Wait | Called::Blocked | Called::Sleeping(_)) {
            self.moved();
        }
        self.turns.until = match called {
            Called::Sleeping(until) => Some(until),
            Called::Wait => self.wait_until(),
            Called::Continue | Called::Sigreturn | Called::Exit(_) | Called::Launch | Called::Fork | Called::Spawn(_) | Called::Blocked | Called::Over | Called::Yield => None,
        };
        let progress = match called {
            Called::Continue | Called::Sigreturn => {
                self.resume(spaces)?;
                if over {
                    self.rotate(spaces, files)?;
                    self.yield_process(files)?;
                }
                Progress::Ran
            }
            Called::Spawn(spawned) => {
                self.spawn(spaces, spawned)?;
                self.resume(spaces)?
            }
            Called::Launch => {
                if self.launch(spaces, files, options)? { Progress::Ran } else { self.resume(spaces)? }
            }
            Called::Fork => {
                self.fork(spaces, files)?;
                self.resume(spaces)?
            }
            Called::Yield => {
                let own = &mut self.libc.kin.account.own;
                own.voluntary = own.voluntary.saturating_add(1);
                self.resume(spaces)?;
                self.rotate(spaces, files)?;
                Progress::Ran
            }
            Called::Over => self.retire(spaces, files)?,
            Called::Wait => {
                self.turns.waits = true;
                self.stall(spaces, files, host)?
            }
            Called::Blocked | Called::Sleeping(_) => self.stall(spaces, files, host)?,
            Called::Exit(code) => return Ok(Step::End(End::Exited(code))),
        };
        Ok(Step::Progress(progress))
    }

    /// 進んだ。
    pub(super) const fn moved(&mut self) {
        self.turns.moved();
        self.family.stalled = 0;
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
        let born = self.turns.make();
        self.turns.others.push_back(Parked { thread, cpu, local: Local::of(spawned.id), pending: Pending::default(), errno: [0; 4], signals: Threaded { mask: self.signals.thread.mask, ..Threaded::default() }, born, waits: false, until: None });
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

    /// 今のスレッドが進めないので次に回す。どれも進めなければ、一番早い期限まで眠り、期限が無ければ外を待つ。
    pub(super) fn stall<R: Region, S: Store, H: Clock>(&mut self, spaces: &mut super::Spaces<R>, files: &mut Files<S>, host: &mut H) -> Result<Progress, End> {
        // (SYSCALL の 2 バイトを戻し、次に同じ呼び出しを行う)
        self.cpu.rip = self.cpu.rip.wrapping_sub(2);
        self.resume(spaces)?;
        self.turns.stalled = self.turns.stalled.saturating_add(1);
        if self.turns.stalled > self.turns.others.len() {
            self.turns.stalled = 0;
            // (他のプロセスに進めるものがあるかもしれない)
            if self.family.stalled < self.family.others.len() {
                self.family.stalled = self.family.stalled.saturating_add(1);
                self.rotate(spaces, files)?;
                self.yield_process(files)?;
                return Ok(Progress::Ran);
            }
            self.family.stalled = 0;
            let nearest = self.nearest();
            self.rotate(spaces, files)?;
            self.yield_process(files)?;
            let Some((deadline, waits)) = nearest else { return Ok(Progress::Waiting) };
            let target = deadline.saturating_sub(BOOTED);
            // (入力を待つスレッドもあれば、届いたものを拾えるように短く区切って眠る)
            let until = if waits { target.min(host.now().nanos().saturating_add(SLICE)) } else { target };
            host.sleep_until(Instant::from_nanos(until));
            return Ok(Progress::Ran);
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
        std::mem::swap(&mut self.signals.thread, &mut other.signals);
        std::mem::swap(&mut self.turns.born, &mut other.born);
        other.waits = std::mem::take(&mut self.turns.waits);
        other.until = self.turns.until.take();
        Ok(())
    }
}
