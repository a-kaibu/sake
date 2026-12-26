//! 実行の統括: 実行ファイルを置き、kome から実行権を借りて命令を実行し、止まった理由ごとに処理する。
//!
//! 一つの実行は、一つの `Kernel` と、スレッドが一つの一つのプロセスを持つ。

use kome::{AddrWidth, Kernel, Limits, ProcessId, ThreadId};
use sake_core::end::Broken;
use sake_core::host::{Clock, Console, Control, Work};
use sake_mem::mem::wanted;
use sake_core::exec::WideExecutor;
use sake_cpu::Flags;
use sake_files::store::Store;
use sake_files::Files;
use sake_guestmem::region::Region;
use sake_macho::{Refusal, Registers};
use sake_num::{Absent, OrAbsent as _};
use sake_process::abort::{Abort, remaining};
use sake_process::space::{Ran, Spaces, Why};
use sake_x64::exec::Exit;
use sake_x64::inst::Trap;
use sake_x64::{Cpu, Reg, canonical};

use crate::calls::{StandardPipe, Libc, stamp};
use crate::dynamic;
use sake_process::input::Input;
use crate::calls::{Outcome as Called, Service};
use crate::end::{End, Signal, Unsupported, state};
use crate::mman::{Layout, ProcessMemory};
use crate::stack::{self, Contents, Taken};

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

/// スタックの上端 (VM_USRSTACK64)。
const STACK_TOP: u64 = 0x7FF7_BFF0_0000;
/// 使えるスタックの大きさ (DFLSSIZ) と、その下の塞いだ所も含めた大きさ (MAXSSIZ)。
const STACK_SIZE: u64 = 8 << 20;
const STACK_WHOLE: u64 = 64 << 20;
/// 利用者が決められない RFLAGS (IOPL・NT・RF)。
const FLAGS_CLEAR: u32 = 0x1_7000;

/// 動いている一つのプロセス。
struct Process<R> {
    spaces: Spaces<R>,
    process: ProcessId,
    layout: Layout,
    thread: ThreadId,
    cpu: Cpu,
    steps: u64,
    pipe: StandardPipe,
    libc: Libc,
}

/// 実行ファイル `exe` を、`contents` の引数と環境で、`executor` で終わるまで実行する。`files` の記述子はプログラムに渡る。
///
/// # 契約
/// - 後: 終わるまで実行した結果。同じ実行ファイル・引数・ファイルなら、出力と終わり方は macOS と同じ @test(every_file_ends_as_on_macos)
/// - 変える: executor, files, host, input
#[flux_rs::spec(fn<H, I, X, S>(&mut H, &mut I, &mut X, &mut Files<S>, &[u8], Contents, Options) -> Outcome)]
pub fn run<H: Clock + Console + Control, I: Input, X: WideExecutor<Cpu, Exit = Exit>, S: Store>(host: &mut H, input: &mut I, executor: &mut X, files: &mut Files<S>, exe: &[u8], contents: Contents<'_>, options: Options) -> Outcome {
    let mut process = match load(host, files, executor.start(), exe, contents, options) {
        Ok(process) => process,
        Err(end) => return Outcome { end, steps: 0 },
    };
    let end = loop {
        match process.step(host, input, executor, files, options) {
            Ok(None) => {}
            Ok(Some(end)) | Err(end) => break end,
        }
    };
    Outcome { end, steps: process.steps }
}

/// 始めるときの CPU。
///
/// # 契約
/// - 後: ファイルの決めたレジスタで、RIP は `entry`、RSP は `pointer` @test(the_registers_come_from_the_file)
///
/// 篩型で絞らない: レジスタの値は全てのビットの並び
fn start(registers: Registers, entry: u64, pointer: u64) -> Cpu {
    const ORDER: [Reg; 16] = [Reg::Rax, Reg::Rbx, Reg::Rcx, Reg::Rdx, Reg::Rdi, Reg::Rsi, Reg::Rbp, Reg::Rsp, Reg::R8, Reg::R9, Reg::R10, Reg::R11, Reg::R12, Reg::R13, Reg::R14, Reg::R15];
    let mut cpu = Cpu::new(entry);
    for (reg, value) in ORDER.into_iter().zip(registers.general) {
        cpu.set_reg(reg, value);
    }
    cpu.set_reg(Reg::Rsp, pointer);
    let [a, b, c, d, ..] = registers.flags.to_le_bytes();
    cpu.flags = Flags::from_bits((u32::from_le_bytes([a, b, c, d]) & !FLAGS_CLEAR) | Flags::IF);
    cpu
}

/// 実行ファイルを置き、最初のスレッドを実行待ちにする。
///
/// # 契約
/// - 拒む: macOS が始めない実行ファイル、扱わない動的リンク、大きすぎる引数、kome の失敗と資源の上限なら `End`
/// - 後: セグメントと始めのスタックを置き、入口から始まるスレッドを持つプロセス
/// - 変える: host, files
/// - 失敗: 変えうる host, files — 実行の識別を取った後で止まる
///
/// 篩型で絞らない: ずらす量はどの値でも (置けなければ kome が拒む)
#[flux_rs::spec(fn<H, R, S>(&mut H, &mut Files<S>, R, &[u8], Contents, Options) -> Result<Process<R>, End>)]
fn load<H: Control, R: Region, S: Store>(host: &mut H, files: &mut Files<S>, region: R, exe: &[u8], contents: Contents<'_>, options: Options) -> Result<Process<R>, End> {
    let image = sake_macho::load(exe, options.slide).map_err(|refusal| match refusal {
        Refusal::Killed(_) => End::Signaled(Signal::Kill),
        Refusal::NotExecutable | Refusal::OtherProcessor | Refusal::BadTable => End::Refused(refusal),
    })?;
    let linked = if image.linker { Some(dynamic::link(exe, &image)?) } else { None };
    let (kernel, _) = Kernel::new(host.begin(), options.limits).map_err(Abort::from)?;
    let (mut spaces, process) = Spaces::alone(kernel, region, AddrWidth::Bits64)?;
    let mut layout = Layout::new(image.lowest);
    let whole = Taken { size: STACK_SIZE, start: STACK_TOP.saturating_sub(STACK_WHOLE) };
    let mut memory = ProcessMemory { space: spaces.of(process), layout: &mut layout };
    memory.place(&image, whole, STACK_TOP)?;
    let (top, taken) = image.stack.map(|top| (top, None)).absent(Absent::Omitted, (STACK_TOP, Some(whole)));
    let stack = stack::initial(top, taken, contents).ok_or(End::ArgumentsTooLong)?;
    // 引数を置けないか、正準でない番地から始まるプログラムは、始まる前に終わらせられる。
    if !canonical(image.entry) || memory.copy_out(files, stack.pointer, &stack.bytes)? < stack.bytes.len() {
        return Err(End::Signaled(Signal::Kill));
    }
    let libc = linked.as_ref().map(|linked| Libc::new(linked.streams())).absent_with(Absent::Omitted, Libc::default);
    let (registers, pointer) = match linked {
        Some(linked) => linked.apply(&mut memory, files, &image, &contents, stack.pointer)?,
        None => (image.registers, stack.pointer),
    };
    let thread = memory.space.thread()?;
    Ok(Process { spaces, process, layout, thread, cpu: start(registers, image.entry, pointer), steps: 0, pipe: StandardPipe::default(), libc })
}

/// CPU の例外の終わり方。
///
/// # 契約
/// - 後: XNU の `user_trap` と `ux_exception` が決めるシグナル (スタックの正準でない番地は SIGILL)。利用者の割り込みの口は対応範囲の外 @test(traps_end_with_the_signal_xnu_chooses)
const fn trapped(trap: Trap) -> End {
    End::Signaled(match trap {
        Trap::DivideError(_) | Trap::FloatError(_) | Trap::SimdError(_) | Trap::Interrupt(4) => Signal::FloatingPoint,
        Trap::InvalidOpcode | Trap::Stack => Signal::IllegalInstruction,
        Trap::Breakpoint | Trap::SingleStep | Trap::Interrupt(3) => Signal::Trap,
        Trap::Interrupt(vector @ 0x80..=0x83) => return End::Unsupported(Unsupported::Interrupt(vector)),
        Trap::Privileged | Trap::TooLong | Trap::Protection | Trap::Interrupt(_) => Signal::Segmentation,
    })
}

impl<R: Region> Process<R> {
    /// メモリ。
    const fn memory(&mut self) -> ProcessMemory<'_, R> {
        ProcessMemory { space: self.spaces.of(self.process), layout: &mut self.layout }
    }

    /// kome の知らせを処理し、実行権を一度借りて進める。
    fn step<H: Clock + Console + Control, I: Input, X: WideExecutor<Cpu, Region = R, Exit = Exit>, S: Store>(&mut self, host: &mut H, input: &mut I, executor: &mut X, files: &mut Files<S>, options: Options) -> Result<Option<End>, End> {
        let left = remaining(host, self.steps, options.step_limit)?;
        let exit = self.execute(host, executor, left)?;
        let end = match exit {
            Exit::Budget => return Ok(None),
            Exit::Syscall => {
                let mut service = Service { memory: ProcessMemory { space: self.spaces.of(self.process), layout: &mut self.layout }, files: &mut *files, host, input, pipe: &mut self.pipe, libc: &mut self.libc };
                match service.call(&mut self.cpu)? {
                    Called::Continue => return self.resume(),
                    Called::Exit(code) => End::Exited(code),
                    Called::Abort => End::Signaled(Signal::Abort),
                }
            }
            Exit::Fault(at) => {
                match self.memory().touch(files, at.addr.get(), wanted(at.access))? {
                    None => return self.resume(),
                    Some(signal) => End::Signaled(signal),
                }
            }
            Exit::TimeStamp => {
                let now = host.now().nanos();
                self.cpu.set_reg(Reg::Rax, now & 0xFFFF_FFFF);
                self.cpu.set_reg(Reg::Rdx, now >> 32);
                self.cpu.rip = self.cpu.rip.wrapping_add(2);
                return self.resume();
            }
            Exit::Trap(trap) => trapped(trap),
            Exit::Unsupported(unsupported) => return Err(End::Unsupported(Unsupported::Instruction(unsupported))),
            Exit::Gate(_) => return Err(state("境界の無い実行が境界で止まった")),
        };
        files.set_now(stamp(host.wall()));
        self.memory().leave(files)?;
        self.spaces.of(self.process).finish()?;
        Ok(Some(end))
    }

    /// `left` 個までの命令を実行し、数える。
    #[flux_rs::spec(fn<H, X>(&mut Self, &mut H, &mut X, u64) -> Result<Exit, End>)]
    fn execute<H: Clock, X: WideExecutor<Cpu, Region = R, Exit = Exit>>(&mut self, host: &mut H, executor: &mut X, left: u64) -> Result<Exit, End> {
        let cpu = &mut self.cpu;
        let ran = self.spaces.of(self.process).turn(self.thread, left, X::base, |memory, budget| {
            let (exit, steps) = executor.advance(cpu, memory, budget).map_err(Broken::Executor)?;
            let why = match exit {
                Exit::Budget => Why::Budget,
                Exit::Fault(_) => Why::Fault,
                Exit::Gate(_) | Exit::Trap(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp => Why::Trap,
            };
            Ok(Ran { exit, why, steps })
        })?;
        host.ran(Work::steps(ran.steps));
        self.steps = self.steps.saturating_add(ran.steps);
        Ok(ran.exit)
    }

    /// 処理を終えたスレッドを実行待ちへ戻す。
    fn resume(&mut self) -> Result<Option<End>, End> {
        self.spaces.of(self.process).resume(self.thread)?;
        Ok(None)
    }
}
