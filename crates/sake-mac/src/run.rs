//! 実行の統括: 実行ファイルを置き、kome から実行権を借りて命令を実行し、止まった理由ごとに処理する。
//!
//! `Kernel` は呼ぶ側の [`Spaces`] が持つので、他の実行と一つのカーネルを分け合える。

use kome::{Kernel, Limits, ProcessId, ThreadId};
use sake_core::end::Broken;
use sake_core::host::{Clock, Console, Control, Work};
use sake_mem::mem::wanted;
use sake_core::exec::WideExecutor;
use sake_files::store::Store;
use sake_files::Files;
use sake_guestmem::region::Region;
use sake_process::abort::{Spent, Abort, remaining};
use sake_process::space::{Ran, Why};
pub use sake_process::space::Spaces;
use sake_x64::exec::Exit;
pub use sake_x64::Cpu;
use sake_x64::Reg;

mod load;
mod processes;
use processes::Family;
mod screen;
mod signals;
mod trap;
use trap::trapped;
mod threads;
use threads::Step;
use crate::calls::Outcome as Called;

use crate::calls::{Pending, StandardPipe, Libc, Signals, stamp};
use sake_process::input::Input;
use crate::calls::Service;
use crate::end::{Linkage, Name, End, Unsupported, state};
use crate::mman::{Layout, ProcessMemory};
use crate::stack::Contents;

/// 実行の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 実行する命令の数の上限。
    pub step_limit: u64,
    /// kome の資源の上限。
    pub limits: Limits,
    /// 置き場所を選ばない実行ファイルをずらす量 (ページの倍数)。macOS は実行のたびに乱数で決めるので、0 (ファイルに書かれた
    /// 番地のまま) を前提にしたプログラムは macOS では動かない。既定は、同じ実行を繰り返せるように決まった 0 でない量。
    pub slide: u64,
}

impl Default for Options {
    fn default() -> Options {
        Options { step_limit: 1_000_000_000, limits: Limits::DEFAULT, slide: 0x123_4000 }
    }
}

/// 実行の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// 終わり方。
    pub end: End,
    /// 実行した命令の数。
    pub steps: u64,
}

/// 一回の実行権で進めた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// 続けられる。
    Ran,
    /// 標準入力か外との通信が届くか終わるまで進めない。
    Waiting,
    /// 終わった。
    Over(End),
}

/// 動いている一つのプロセス。
pub struct Process {
    process: ProcessId,
    layout: Layout,
    thread: ThreadId,
    cpu: Cpu,
    steps: u64,
    pipe: StandardPipe,
    libc: Libc,
    pending: Pending,
    signals: Signals,
    turns: threads::Turns,
    /// `files` でのこのプロセスの番号。
    pid: u32,
    family: Family,
}

/// 実行ファイル `exe` を、`contents` の引数と環境で、`executor` で終わるまで実行する。`files` の記述子はプログラムに渡る。
///
/// # 契約
/// - 後: 終わるまで実行した結果。同じ実行ファイル・引数・ファイルなら、出力と終わり方は macOS と同じ @test(every_file_ends_as_on_macos)
#[flux_rs::spec(fn<H, I, X, S>(&mut H, &mut I, &mut X, &mut Files<S>, &[u8], Contents, Options) -> Outcome)]
pub fn run<H: Clock + Console + Control, I: Input, X: WideExecutor<Cpu, Exit = Exit>, S: Store>(host: &mut H, input: &mut I, executor: &mut X, files: &mut Files<S>, exe: &[u8], contents: Contents<'_>, options: Options) -> Outcome {
    run_between(host, input, executor, files, Program { exe, contents }, options, |input, _, progress| match progress {
        // (進めるものは他に無いので、ホストで待つ)
        Progress::Waiting => input.wait(None).map(|_| ()).map_err(End::Host),
        Progress::Ran | Progress::Over(_) => Ok(()),
    })
}

/// 実行する実行ファイルと、その引数と環境。
pub struct Program<'a> {
    /// 実行ファイルの中身。
    pub exe: &'a [u8],
    /// 引数と環境。
    pub contents: Contents<'a>,
}

/// [`run`] と同じく実行し、区切りごとに `between` を呼ぶ (外との通信を運ぶ呼ぶ側のため)。[`Progress::Waiting`] で
/// 待つのも `between` がする。
///
/// # 契約
/// - 後: 終わるまで実行した結果。`between` が断れば、その終わり方
#[flux_rs::spec(fn<H, I, X, S, F>(&mut H, &mut I, &mut X, &mut Files<S>, Program, Options, F) -> Outcome)]
pub fn run_between<H: Clock + Console + Control, I: Input, X: WideExecutor<Cpu, Exit = Exit>, S: Store, F: FnMut(&mut I, &mut Files<S>, &Progress) -> Result<(), End>>(host: &mut H, input: &mut I, executor: &mut X, files: &mut Files<S>, program: Program<'_>, options: Options, mut between: F) -> Outcome {
    let Program { exe, contents } = program;
    let mut spaces = match spaces(host, executor.start(), options.limits) {
        Ok(spaces) => spaces,
        Err(end) => return Outcome { end, steps: 0 },
    };
    let mut process = match Process::load(&mut spaces, files, exe, contents, options) {
        Ok(process) => process,
        Err(end) => return Outcome { end, steps: 0 },
    };
    let end = loop {
        let progress = match process.step(&mut spaces, host, input, executor, files, options) {
            Ok(progress) => progress,
            Err(end) => break end,
        };
        if let Err(end) = between(input, files, &progress) {
            break end;
        }
        if let Progress::Over(end) = progress {
            break end;
        }
    };
    Outcome { end, steps: process.steps() }
}

/// 新しいカーネルの、まだプロセスの無い空間。
///
/// # 契約
/// - 拒む: kome の失敗と資源の上限なら `End`
/// - 後: プロセスの無い空間
/// - 失敗: 変えうる host — 実行の識別を取った後で止まる
pub fn spaces<H: Control, R: Region>(host: &mut H, region: R, limits: Limits) -> Result<Spaces<R>, End> {
    let (kernel, _) = Kernel::new(host.begin(), limits).map_err(Abort::from)?;
    Ok(Spaces::new(kernel, region)?)
}

impl Process {
    /// 実行した命令の数。
    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }
}

impl Process {
    /// メモリ。
    const fn memory<'a, R: Region>(&'a mut self, spaces: &'a mut Spaces<R>) -> ProcessMemory<'a, R> {
        ProcessMemory { space: spaces.of(self.process), layout: &mut self.layout }
    }

    /// kome の知らせを処理し、実行権を一度借りて進める。
    ///
    /// # 契約
    /// - 後: 進めた結果。標準入力の読み出しで何も届いていなければ、状態を変えずに `Waiting` を返し、次の呼び出しで同じ呼び出しからやり直す
    /// - 失敗: 変えうる self, spaces, host, input, executor, files — 途中まで処理して止まる
    pub fn step<R: Region, H: Clock + Console + Control, I: Input, X: WideExecutor<Cpu, Region = R, Exit = Exit>, S: Store>(&mut self, spaces: &mut Spaces<R>, host: &mut H, input: &mut I, executor: &mut X, files: &mut Files<S>, options: Options) -> Result<Progress, End> {
        let left = remaining(host, Spent { steps: self.steps, limit: options.step_limit })?;
        let company = !self.family.others.is_empty();
        let left = self.turns.sliced(left, company);
        if let Some(end) = self.deliver(spaces, files)? {
            return self.finish(spaces, host, files, end);
        }
        let before = self.steps;
        let exit = self.execute(spaces, host, executor, left)?;
        let over = self.turns.used(self.steps.saturating_sub(before), company);
        let end = match exit {
            Exit::Budget => {
                self.moved();
                if over {
                    let own = &mut self.libc.kin.account.own;
                    own.involuntary = own.involuntary.saturating_add(u64::from(company));
                    self.rotate(spaces, files)?;
                    self.yield_process(files)?;
                }
                return Ok(Progress::Ran);
            }
            Exit::Syscall => {
                self.libc.kin.company = company;
                if sake_mac_core::membership::asks(self.cpu.reg(Reg::Rax)) {
                    self.enroll();
                }
                let asked = host.now().nanos();
                let mut service = Service { memory: ProcessMemory { space: spaces.of(self.process), layout: &mut self.layout }, files: &mut *files, host, input, pipe: &mut self.pipe, libc: &mut self.libc, pending: &mut self.pending, signals: &mut self.signals };
                let called = service.call(&mut self.cpu)?;
                let own = &mut self.libc.kin.account.own;
                own.system = own.system.saturating_add(host.now().nanos().saturating_sub(asked));
                if matches!(called, Called::Sigreturn)
                    && let Some(end) = self.sigreturn(spaces, files)?
                {
                    return self.finish(spaces, host, files, end);
                }
                if let Some(end) = self.deliver(spaces, files)? {
                    return self.finish(spaces, host, files, end);
                }
                match self.called(spaces, files, host, (called, over), options)? {
                    Step::Progress(progress) => return Ok(progress),
                    Step::End(end) => end,
                }
            }
            Exit::Fault(at) => {
                // (自前に無い名前を呼んだか読んだ)
                if let Some(name) = sake_mac_core::bind::touched(&self.libc.loaded.absent, at.addr.get()) {
                    return Err(End::Unsupported(Unsupported::Linking(Linkage::Symbol(Name::new(name)))));
                }
                match self.memory(spaces).touch(files, at.addr.get(), wanted(at.access))? {
                    None => {
                        let own = &mut self.libc.kin.account.own;
                        own.faults = own.faults.saturating_add(1);
                        return self.resume(spaces);
                    }
                    Some(signal) => match self.exception(spaces, files, signals::page(signal, at.addr.get(), wanted(at.access)), signal)? {
                        None => return self.resume(spaces),
                        Some(end) => end,
                    },
                }
            }
            Exit::TimeStamp => {
                let now = host.now().nanos();
                self.cpu.set_reg(Reg::Rax, now & 0xFFFF_FFFF);
                self.cpu.set_reg(Reg::Rdx, now >> 32);
                self.cpu.rip = self.cpu.rip.wrapping_add(2);
                return self.resume(spaces);
            }
            Exit::Trap(trap) => match signals::trap(trap, self.cpu.rip) {
                Some((exception, default)) => match self.exception(spaces, files, exception, default)? {
                    None => return self.resume(spaces),
                    Some(end) => end,
                },
                None => trapped(trap),
            },
            Exit::Unsupported(unsupported) => return Err(End::Unsupported(Unsupported::Instruction(unsupported))),
            Exit::LoadSegment(load) => return Err(End::Unsupported(Unsupported::Segment(load.selector()))),
            Exit::System(_) | Exit::Far(_) => return Err(End::Unsupported(Unsupported::Descriptor)),
            Exit::Gate(_) => return Err(state("境界の無い実行が境界で止まった")),
        };
        self.finish(spaces, host, files, end)
    }

    /// プロセスを `end` で終わらせる。
    fn finish<R: Region, H: Clock, S: Store>(&mut self, spaces: &mut Spaces<R>, host: &mut H, files: &mut Files<S>, end: End) -> Result<Progress, End> {
        files.set_now(stamp(host.wall()));
        self.observe(spaces)?;
        self.memory(spaces).leave(files)?;
        spaces.of(self.process).finish()?;
        self.leave(files, host, end)
    }

    /// 置いてあるメモリを、最大に数える。
    fn observe<R: Region>(&mut self, spaces: &mut Spaces<R>) -> Result<(), End> {
        let resident = spaces.of(self.process).resident()?;
        let own = &mut self.libc.kin.account.own;
        own.peak = own.peak.max(resident);
        Ok(())
    }

    /// `left` 個までの命令を実行し、数える。
    #[flux_rs::spec(fn<R, H, X>(&mut Self, &mut Spaces<R>, &mut H, &mut X, u64) -> Result<Exit, End>)]
    fn execute<R: Region, H: Clock, X: WideExecutor<Cpu, Region = R, Exit = Exit>>(&mut self, spaces: &mut Spaces<R>, host: &mut H, executor: &mut X, left: u64) -> Result<Exit, End> {
        let started = host.now().nanos();
        let cpu = &mut self.cpu;
        let ran = spaces.of(self.process).turn(self.thread, left, X::base, |memory, budget| {
            let (exit, steps) = executor.advance(cpu, memory, budget).map_err(Broken::Executor)?;
            let exit = cpu.settle_untabled_far(memory, exit);
            let why = match exit {
                Exit::Budget => Why::Budget,
                Exit::Fault(_) => Why::Fault,
                Exit::Gate(_) | Exit::Trap(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) | Exit::System(_) | Exit::Far(_) => Why::Trap,
            };
            Ok(Ran { exit, why, steps })
        })?;
        host.ran(Work::steps(ran.steps));
        self.steps = self.steps.saturating_add(ran.steps);
        let own = &mut self.libc.kin.account.own;
        own.user = own.user.saturating_add(host.now().nanos().saturating_sub(started));
        Ok(ran.exit)
    }

    /// 処理を終えたスレッドを実行待ちへ戻す。
    fn resume<R: Region>(&self, spaces: &mut Spaces<R>) -> Result<Progress, End> {
        spaces.of(self.process).resume(self.thread)?;
        Ok(Progress::Ran)
    }
}
