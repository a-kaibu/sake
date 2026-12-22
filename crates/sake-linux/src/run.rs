//! 実行統括: 実行ファイルを置き、kome から実行権を借りて命令を実行し、止まった理由ごとに処理する。
//!
//! 一つの実行は、一つの `Kernel` と、スレッドが一つの一つのプロセスを持つ。OS の番号や errno は知らない:
//! システムコールの割り込みは [`crate::calls`]、伸びるスタックは [`crate::mman`] に渡す。

use kome::{Budget, Effect, ExitCode, Kernel, Limits, RunPermit, Start, Stop, ThreadFate, ThreadId, WorkerId};
use sake::end::Broken;
use sake::host::{Clock, Console, Control};
use sake::run::Executor;
use sake_cpu::{Cpu, Reg};
use sake_cpu::exec::{Exit, cpuid};
use sake_cpu::inst::Trap;
use sake_cpu::segment::Selectors;

use crate::calls::{self, Service};
use crate::elf::{self, ElfError};
use crate::end::{End, Signal, Unsupported, state};
use crate::input::Input;
use crate::mman::{LOWEST, ProcessMemory, TASK_END};
use crate::segments::{Refused, Segments};
use crate::signals::{Fate, Signals};
use crate::space::Space;
use crate::stack::{self, Contents};
use crate::thread::Thread;

/// 実行の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 実行する命令の数の上限。
    pub step_limit: u64,
    /// kome の資源の上限。
    pub limits: Limits,
    /// mmap で置ける最も低い番地 (vm.mmap_min_addr)。
    pub lowest: u32,
}

impl Default for Options {
    /// マッピングの数は Linux の既定 (vm.max_map_count) と同じ。
    fn default() -> Options {
        Options { step_limit: 1_000_000_000, limits: Limits::DEFAULT.with_mappings(65_530).with_backings(65_530), lowest: LOWEST }
    }
}

/// 実行の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// 終わり方。
    pub end: End,
    /// 実行した命令の数。
    pub steps: u64,
    /// 同時に置いていたゲストの内容のバイト数の最大。
    pub peak_guest_bytes: u64,
}

const WORKER: WorkerId = WorkerId::new(0);
/// CPUID の番号 1 (機能の語は EDX)。
const FEATURE_LEAF: u32 = 1;
/// RDTSC の長さ。
const TIME_STAMP_LEN: u32 = 2;

/// 動いている一つのプロセス。
struct Process<R> {
    memory: ProcessMemory<R>,
    thread: ThreadId,
    own: Thread,
    cpu: Cpu,
    segments: Segments,
    signals: Signals,
    steps: u64,
}

/// 実行ファイル `exe` を、`contents` の引数と環境で、終わるまで実行する。
///
/// # 契約
/// - 後: 終わるまで実行した結果。同じ実行ファイル・引数・入力なら、出力と終わり方は Linux と同じ @test(sort_orders_like_linux)
/// - 変える: executor, host, input
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn<H, I, X>(&mut H, &mut I, &mut X, &[u8], Contents, Options) -> Outcome)]
pub fn run<H: Clock + Console + Control, I: Input, X: Executor>(host: &mut H, input: &mut I, executor: &mut X, exe: &[u8], contents: Contents<'_>, options: Options) -> Outcome {
    let region = executor.begin();
    let mut process = match load(host, input, region, exe, contents, options) {
        Ok(process) => process,
        Err(end) => return Outcome { end, steps: 0, peak_guest_bytes: 0 },
    };
    let end = loop {
        match process.advance(host, input, executor, options) {
            Ok(None) => {}
            Ok(Some(end)) | Err(end) => break end,
        }
    };
    Outcome { end, steps: process.steps, peak_guest_bytes: process.memory.space.peak_bytes() }
}

/// 実行ファイルを置き、最初のスレッドを実行待ちにする。
///
/// # 契約
/// - 拒む: 読めないか扱わない実行ファイル、大きすぎる引数、乱数を作れないホスト、kome の失敗と資源の上限なら `End`
/// - 後: 区画と最初のスタックを置き、入口から始まるスレッドを持つプロセス
/// - 変える: host, input
/// - 失敗: 変えうる host, input — 乱数か実行の識別を取った後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn<H, I, R>(&mut H, &mut I, R, &[u8], Contents, Options) -> Result<Process<R>, End>)]
fn load<H: Control, I: Input, R: sake_guestmem::region::Region>(host: &mut H, input: &mut I, region: R, exe: &[u8], contents: Contents<'_>, options: Options) -> Result<Process<R>, End> {
    let image = elf::parse(exe, TASK_END).map_err(|error| match error {
        ElfError::Unsupported(feature) => End::Unsupported(Unsupported::Image(feature)),
        ElfError::Malformed(malformed) => End::BadImage(malformed),
    })?;
    let [.., features] = cpuid::leaf(FEATURE_LEAF);
    let mut random = [0; 16];
    input.random(&mut random).map_err(End::Host)?;
    let stack = stack::initial(TASK_END, &image, contents, features, random).ok_or(End::ArgumentsTooLong)?;
    let (kernel, _) = Kernel::new(host.begin(), options.limits)?;
    let (mark, entry) = (image.stack, image.entry);
    let mut memory = ProcessMemory::new(Space::new(kernel, region)?, image, u64::from(options.lowest))?;
    memory.place_stack(&stack, mark)?;
    let owner = memory.space.process();
    let (thread, _) = memory.space.kernel.create_thread(owner, Start::Ready)?;
    let mut cpu = Cpu::new(entry.get());
    cpu.set_reg(Reg::Esp, stack.pointer.get());
    cpu.selectors = Selectors::LINUX;
    Ok(Process { memory, thread, own: Thread::new(contents.path, contents.identity), cpu, segments: Segments::default(), signals: Signals::default(), steps: 0 })
}

/// CPU のアクセスの種類の、kome での種類。
///
/// # 契約
/// - 後: 同じ種類
const fn access(access: sake_cpu::exec::Access) -> kome::Access {
    match access {
        sake_cpu::exec::Access::Read => kome::Access::Read,
        sake_cpu::exec::Access::Write => kome::Access::Write,
        sake_cpu::exec::Access::Execute => kome::Access::Execute,
    }
}

/// 止まった理由のシグナル。
///
/// # 契約
/// - 後: Linux が利用者のプロセスに送るシグナル。システムコールでない割り込みは、許されない命令と同じ @test(faults_end_with_the_same_signal_as_linux)
const fn signal(trap: Trap) -> Signal {
    match trap {
        Trap::DivideError(_) | Trap::FloatError(_) | Trap::SimdError(_) => Signal::FloatingPoint,
        Trap::InvalidOpcode => Signal::IllegalInstruction,
        Trap::Breakpoint | Trap::SingleStep | Trap::Interrupt(3) => Signal::Trap,
        Trap::Privileged | Trap::TooLong | Trap::Overflow | Trap::Interrupt(_) | Trap::Protection => Signal::Segmentation,
    }
}

impl<R: sake_guestmem::region::Region> Process<R> {
    /// kome の知らせを処理し、実行権を一度借りて進める。
    ///
    /// # 契約
    /// - 拒む: 扱わないもの、ホストか kome の失敗なら `End`
    /// - 後: プロセスが終わっていればその終わり方、続くなら `None`
    /// - 変える: executor, host, self
    /// - 失敗: 変えうる executor, host, self — 進める途中で止まる
    fn advance<H: Clock + Console + Control, I: Input, X: Executor<Region = R>>(&mut self, host: &mut H, input: &mut I, executor: &mut X, options: Options) -> Result<Option<End>, End> {
        if host.halted() {
            return Ok(Some(End::Halted));
        }
        if self.steps >= options.step_limit {
            return Ok(Some(End::StepLimit));
        }
        self.drain()?;
        let permit = self.memory.space.kernel.grant(WORKER)?.ok_or(state("実行待ちのスレッドが無い"))?;
        let budget = permit.budget().get().min(options.step_limit.saturating_sub(self.steps));
        let exit = self.execute(host, executor, permit, budget)?;
        let end = match exit {
            Exit::Budget => return Ok(None),
            Exit::Trap(Trap::Interrupt(calls::VECTOR)) => {
                let mut service = Service { memory: &mut self.memory, host, input, thread: &mut self.own, segments: &mut self.segments, signals: &mut self.signals };
                match service.call(&mut self.cpu)? {
                    calls::Outcome::Continue => {
                        self.cpu.selectors = self.cpu.selectors.returned();
                        return self.resume();
                    }
                    calls::Outcome::Exit(code) => End::Exited(code),
                    calls::Outcome::Killed(signal) => End::Signaled(signal),
                }
            }
            Exit::Fault(at) => {
                if self.memory.touch(at.addr, access(at.access))? {
                    self.cpu.selectors = self.cpu.selectors.returned();
                    return self.resume();
                }
                self.failed(Signal::Segmentation)?
            }
            Exit::TimeStamp => {
                let [b0, b1, b2, b3, b4, b5, b6, b7] = host.now().nanos().to_le_bytes();
                self.cpu.set_reg(Reg::Eax, u32::from_le_bytes([b0, b1, b2, b3]));
                self.cpu.set_reg(Reg::Edx, u32::from_le_bytes([b4, b5, b6, b7]));
                self.cpu.eip = self.cpu.eip.wrapping_add(TIME_STAMP_LEN);
                return self.resume();
            }
            Exit::LoadSegment(load) => match self.segments.resolve(load.register(), load.selector()) {
                Ok(base) => match self.cpu.load_segment(load, base) {
                    None => return self.resume(),
                    Some(trap) => self.failed(signal(trap))?,
                },
                Err(Refused::Protection) => self.failed(Signal::Segmentation)?,
                Err(Refused::Partial) => return Err(End::Unsupported(Unsupported::Segment { eip: self.cpu.eip, selector: load.selector() })),
            },
            Exit::Trap(trap) => self.failed(signal(trap))?,
            Exit::Unsupported(unsupported) => {
                let bytes = unsupported.bytes.get(..usize::from(unsupported.len)).unwrap_or(&unsupported.bytes).to_vec();
                return Err(End::Unsupported(Unsupported::Instruction { eip: unsupported.eip, bytes }));
            }
            Exit::Gate(_) => return Err(state("境界の無い実行が境界で止まった")),
        };
        self.finish()?;
        Ok(Some(end))
    }

    /// 命令の失敗のシグナル `signal` での終わり方。
    ///
    /// # 契約
    /// - 拒む: ゲストの関数が処理するなら `Unsupported::Handler`
    /// - 後: シグナルでの終わり @test(faults_end_with_the_same_signal_as_linux) @test(signal_calls_match_linux)
    fn failed(&self, signal: Signal) -> Result<End, End> {
        match self.signals.fate(signal) {
            Fate::Ends => Ok(End::Signaled(signal)),
            Fate::Handled => Err(End::Unsupported(Unsupported::Handler { eip: self.cpu.eip, signal })),
        }
    }

    /// 実行権 `permit` で `budget` 個までの命令を実行し、実行権を返す。
    ///
    /// # 契約
    /// - 前: `permit` は今借りた、このプロセスのスレッドの実行権 @caller
    /// - 拒む: 実行器かメモリの経路の障害、kome が実行権を受け取らなければ `End`
    /// - 後: 止まった理由
    /// - 変える: executor, host, self
    /// - 失敗: 変えうる executor, host, self — 実行した後で止まる
    /// - 順序: CPU の状態を保存してから実行権を返す
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<H, X>(&mut Self, &mut H, &mut X, RunPermit, u64) -> Result<Exit, End>)]
    fn execute<H: Clock, X: Executor<Region = R>>(&mut self, host: &mut H, executor: &mut X, permit: RunPermit, budget: u64) -> Result<Exit, End> {
        let (ran, fault) = self.memory.space.run(&permit, executor, &mut self.cpu, budget)?;
        self.steps = self.steps.saturating_add(ran.steps);
        host.ran(ran.steps);
        let stop = match ran.exit {
            Exit::Budget if ran.steps >= permit.budget().get() => Stop::BudgetExhausted,
            Exit::Budget => Stop::Yielded,
            Exit::Fault(_) => Stop::Fault(fault.ok_or(state("メモリの失敗の理由が無い"))?),
            Exit::Gate(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) => Stop::Trap,
        };
        let fate = self.memory.space.kernel.relinquish(permit, stop, Budget::new(ran.steps)).map_err(|refused| End::from(refused.error()))?;
        match (fate, ran.exit) {
            (ThreadFate::Ready, Exit::Budget) | (ThreadFate::Servicing, _) => Ok(ran.exit),
            (ThreadFate::Ready | ThreadFate::Exited(_), _) => Err(state("実行権を返したスレッドの行き先")),
        }
    }

    /// 処理を終えたスレッドを実行待ちへ戻す。
    ///
    /// # 契約
    /// - 拒む: kome が拒めば `End`
    /// - 後: スレッドは実行待ち
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — kome が拒めば何も変えない
    fn resume(&mut self) -> Result<Option<End>, End> {
        self.memory.space.kernel.continue_thread(self.thread)?;
        Ok(None)
    }

    /// kome の知らせを全て処理する。プロセスが回収されたかを返す。
    ///
    /// # 契約
    /// - 拒む: 台帳に無い実体の回収か、出していない要求の知らせなら内部の状態の誤り
    /// - 後: 知らせは残っていない。プロセスが回収されていれば真
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 知らせを受け取った後で止まる
    fn drain(&mut self) -> Result<bool, End> {
        let mut gone = false;
        while let Some(effect) = self.memory.space.kernel.poll_effect() {
            match effect {
                Effect::Interrupt { .. } | Effect::ObjectReclaimed { .. } | Effect::ThreadExited { .. } => {}
                Effect::ProcessExited { .. } => self.memory.space.exited(),
                Effect::ProcessReclaimed { .. } => gone = true,
                Effect::BackingReclaimed { backing } => self.memory.space.reclaimed(backing)?,
                Effect::WaitDone { .. } | Effect::IoSubmit { .. } | Effect::IoCancel { .. } => return Err(state("出していない待ちか要求の知らせ")),
            }
        }
        Ok(gone)
    }

    /// プロセスを終わらせ、資源が残っていないことを確かめる。
    ///
    /// # 契約
    /// - 拒む: 回収されないか、資源が残っていれば内部の障害
    /// - 後: kome の資源と内容の台帳は空
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 終わらせた後で漏れが分かる
    /// - 順序: 知らせを全て受け取ってから数える
    fn finish(&mut self) -> Result<(), End> {
        let process = self.memory.space.process();
        self.memory.space.kernel.exit_process(process, ExitCode::new(0))?;
        let gone = self.drain()?;
        let census = self.memory.space.kernel.census();
        let counts = [census.processes(), census.threads(), census.objects(), census.backings(), census.timers(), census.ios()];
        if gone && counts == [0; 6] && self.memory.space.is_released() { Ok(()) } else { Err(End::Broken(Broken::Leak)) }
    }
}
