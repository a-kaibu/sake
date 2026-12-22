//! 実行の統括: 実行ファイルを置き、kome から実行権を借りて命令を実行し、止まった理由ごとに処理する。
//!
//! 一つの実行は、一つの `Kernel` と、スレッドが一つの一つのプロセスを持つ。

use kome::{AddrWidth, Kernel, Limits, MemFault, MemFaultKind, Prot, ThreadId};
use sake::end::Broken;
use sake::host::{Clock, Console, Control};
use sake::mem::Memory;
use sake::run::WideExecutor;
use sake_cpu::Flags;
use sake_files::store::Store;
use sake_files::Files;
use sake_guestmem::region::{Region, VecRegion};
use sake_macho::{Refusal, Registers, Rights};
use sake_process::abort::{Abort, remaining};
use sake_process::space::{Ran, Space, Why};
use sake_x64::exec::{self, Exit};
use sake_x64::inst::Trap;
use sake_x64::{Cpu, Reg, canonical};

use crate::calls::{Outcome as Called, Service};
use crate::end::{End, Signal, Unsupported, state};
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

/// 参照実行器。
#[derive(Clone, Copy, Debug)]
pub struct Reference;

impl WideExecutor<Cpu> for Reference {
    type Region = VecRegion;
    type Exit = Exit;

    fn start(&mut self) -> VecRegion {
        VecRegion::default()
    }

    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (無いことを返すだけ)
    #[flux_rs::spec(fn(&VecRegion) -> Option<u32>)]
    fn base(_: &VecRegion) -> Option<u32> {
        None
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Cpu, &mut Memory, u64) -> Result<(Exit, u64), &str>)]
    fn advance(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, budget: u64) -> Result<(Exit, u64), &'static str> {
        let ran = exec::run(cpu, memory, None, budget);
        Ok((ran.exit, ran.steps))
    }
}

/// 動いている一つのプロセス。
struct Process<R> {
    space: Space<R>,
    thread: ThreadId,
    cpu: Cpu,
    steps: u64,
}

/// 実行ファイル `exe` を、`contents` の引数と環境で、`executor` で終わるまで実行する。`files` の記述子はプログラムに渡る。
///
/// # 契約
/// - 後: 終わるまで実行した結果。同じ実行ファイル・引数・ファイルなら、出力と終わり方は macOS と同じ @test(every_file_ends_as_on_macos)
/// - 変える: executor, files, host
#[flux_rs::spec(fn<H, X, S>(&mut H, &mut X, &mut Files<S>, &[u8], Contents, Options) -> Outcome)]
pub fn run<H: Clock + Console + Control, X: WideExecutor<Cpu, Exit = Exit>, S: Store>(host: &mut H, executor: &mut X, files: &mut Files<S>, exe: &[u8], contents: Contents<'_>, options: Options) -> Outcome {
    let mut process = match load(host, executor.start(), exe, contents, options) {
        Ok(process) => process,
        Err(end) => return Outcome { end, steps: 0 },
    };
    let end = loop {
        match process.step(host, executor, files, options) {
            Ok(None) => {}
            Ok(Some(end)) | Err(end) => break end,
        }
    };
    Outcome { end, steps: process.steps }
}

/// 範囲の権限。
///
/// # 契約
/// - 後: 同じ種類のアクセスを許す kome の権限 @test(every_file_ends_as_on_macos)
const fn prot(rights: Rights) -> Prot {
    match rights {
        Rights::None => Prot::NONE,
        Rights::Read => Prot::READ,
        Rights::ReadWrite => Prot::READ_WRITE,
        Rights::ReadExecute => Prot::READ_EXECUTE,
        Rights::All => Prot::READ_WRITE_EXECUTE,
    }
}

/// 始めるときの CPU。
///
/// # 契約
/// - 後: ファイルの決めたレジスタで、RIP は `entry`、RSP は `pointer` @test(the_registers_come_from_the_file)
///
/// 篩型で絞らない: レジスタの値は全てのビットの並び
#[flux_rs::spec(fn(Registers, u64, u64) -> Cpu)]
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
/// - 拒む: macOS が始めない実行ファイル、動的リンカの要る実行ファイル、大きすぎる引数、kome の失敗と資源の上限なら `End`
/// - 後: セグメントと始めのスタックを置き、入口から始まるスレッドを持つプロセス
/// - 変える: host
/// - 失敗: 変えうる host — 実行の識別を取った後で止まる
///
/// 篩型で絞らない: ずらす量はどの値でも (置けなければ kome が拒む)
#[flux_rs::spec(fn<H, R>(&mut H, R, &[u8], Contents, Options) -> Result<Process<R>, End>)]
fn load<H: Control, R: Region>(host: &mut H, region: R, exe: &[u8], contents: Contents<'_>, options: Options) -> Result<Process<R>, End> {
    let image = sake_macho::load(exe, options.slide).map_err(|refusal| match refusal {
        Refusal::Killed(_) => End::Signaled(Signal::Kill),
        Refusal::NotExecutable | Refusal::OtherProcessor | Refusal::BadTable => End::Refused(refusal),
    })?;
    if image.linker {
        return Err(End::Unsupported(Unsupported::Linker));
    }
    let (kernel, _) = Kernel::new(host.begin(), options.limits).map_err(Abort::from)?;
    let mut space = Space::new(kernel, AddrWidth::Bits64, region)?;
    for region in &image.regions {
        let end = region.start.saturating_add(region.size);
        if region.rights == Rights::None && region.bytes.is_empty() {
            space.bar(region.start, end)?.map_err(Abort::Limit)?;
        } else {
            space.place(region.start, end, prot(region.rights), region.bytes)?.map_err(Abort::Limit)?;
        }
    }
    let taken = Taken { size: STACK_SIZE, start: STACK_TOP.saturating_sub(STACK_WHOLE) };
    let (top, taken) = if let Some(top) = image.stack {
        (top, None)
    } else {
        let usable = STACK_TOP.saturating_sub(STACK_SIZE);
        space.bar(taken.start, usable)?.map_err(Abort::Limit)?;
        space.place(usable, STACK_TOP, Prot::READ_WRITE, &[])?.map_err(Abort::Limit)?;
        (STACK_TOP, Some(taken))
    };
    let stack = stack::initial(top, taken, contents).ok_or(End::ArgumentsTooLong)?;
    // 引数を置けないか、正準でない番地から始まるプログラムは、始まる前に終わらせられる。
    if !canonical(image.entry) || !space.write(stack.pointer, &stack.bytes)? {
        return Err(End::Signaled(Signal::Kill));
    }
    let thread = space.thread()?;
    Ok(Process { space, thread, cpu: start(image.registers, image.entry, stack.pointer), steps: 0 })
}

/// 触れられない番地のシグナル。
///
/// # 契約
/// - 拒む: ここで使わない種類の失敗なら内部の状態の誤り
/// - 後: 何も無ければ SIGSEGV、許されなければ SIGBUS @test(every_file_ends_as_on_macos)
const fn fault_signal(fault: MemFault) -> Result<Signal, End> {
    match fault.kind() {
        MemFaultKind::Unmapped => Ok(Signal::Segmentation),
        MemFaultKind::Reserved | MemFaultKind::Denied => Ok(Signal::Bus),
        MemFaultKind::CopyOnWrite | MemFaultKind::Guarded => Err(state("使わない種類のページに触れた")),
    }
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
    /// kome の知らせを処理し、実行権を一度借りて進める。
    ///
    /// # 契約
    /// - 拒む: 扱わないもの、ホストか kome の失敗なら `End`
    /// - 後: プロセスが終わっていればその終わり方、続くなら `None`
    /// - 変える: executor, files, host, self
    /// - 失敗: 変えうる executor, files, host, self — 進める途中で止まる
    fn step<H: Clock + Console + Control, X: WideExecutor<Cpu, Region = R, Exit = Exit>, S: Store>(&mut self, host: &mut H, executor: &mut X, files: &mut Files<S>, options: Options) -> Result<Option<End>, End> {
        let left = remaining(host, self.steps, options.step_limit)?;
        let (exit, fault) = self.execute(host, executor, left)?;
        let end = match exit {
            Exit::Budget => return Ok(None),
            Exit::Syscall => {
                let mut service = Service { space: &mut self.space, files: &mut *files, host };
                match service.call(&mut self.cpu)? {
                    Called::Continue => return self.resume(),
                    Called::Exit(code) => End::Exited(code),
                }
            }
            Exit::Fault(_) => End::Signaled(fault_signal(fault.ok_or(state("メモリの失敗の理由が無い"))?)?),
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
        self.space.finish()?;
        Ok(Some(end))
    }

    /// `left` 個までの命令を実行し、数える。
    ///
    /// # 契約
    /// - 拒む: 実行器かメモリの経路の障害、kome の失敗なら `End`
    /// - 後: 止まった理由と、最後に失敗したアクセスの理由
    /// - 変える: executor, host, self
    /// - 失敗: 変えうる executor, host, self — 実行した後で止まる
    ///
    /// 篩型で絞らない: 実行量はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<H, X>(&mut Self, &mut H, &mut X, u64) -> Result<(Exit, Option<MemFault>), End>)]
    fn execute<H: Clock, X: WideExecutor<Cpu, Region = R, Exit = Exit>>(&mut self, host: &mut H, executor: &mut X, left: u64) -> Result<(Exit, Option<MemFault>), End> {
        let cpu = &mut self.cpu;
        let (ran, fault) = self.space.turn(left, X::base, |memory, budget| {
            let (exit, steps) = executor.advance(cpu, memory, budget).map_err(Broken::Executor)?;
            let why = match exit {
                Exit::Budget => Why::Budget,
                Exit::Fault(_) => Why::Fault,
                Exit::Gate(_) | Exit::Trap(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp => Why::Trap,
            };
            Ok(Ran { exit, why, steps })
        })?;
        host.ran(ran.steps);
        self.steps = self.steps.saturating_add(ran.steps);
        Ok((ran.exit, fault))
    }

    /// 処理を終えたスレッドを実行待ちへ戻す。
    ///
    /// # 契約
    /// - 拒む: kome が拒めば `End`
    /// - 後: スレッドは実行待ち
    /// - 変える: self.space
    /// - 失敗: 何も変えない
    fn resume(&mut self) -> Result<Option<End>, End> {
        self.space.resume(self.thread)?;
        Ok(None)
    }
}
