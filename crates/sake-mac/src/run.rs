//! 実行の統括: 実行ファイルを置き、kome から実行権を借りて命令を実行し、止まった理由ごとに処理する。
//!
//! プロセスはスレッドが一つ。`Kernel` は呼ぶ側の [`Spaces`] が持つので、他の実行と一つのカーネルを分け合える。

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
use sake_process::abort::{Spent, Abort, remaining};
use sake_process::space::{Ran, Why};
pub use sake_process::space::Spaces;
use sake_x64::exec::Exit;
use sake_x64::inst::Trap;
pub use sake_x64::Cpu;
use sake_x64::{Reg, canonical};

use crate::calls::{Pending, StandardPipe, Libc, stamp};
use crate::calls::{Messaging, Refused};
use sake_scene::Scene;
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
}

/// 実行ファイル `exe` を、`contents` の引数と環境で、`executor` で終わるまで実行する。`files` の記述子はプログラムに渡る。
///
/// # 契約
/// - 後: 終わるまで実行した結果。同じ実行ファイル・引数・ファイルなら、出力と終わり方は macOS と同じ @test(every_file_ends_as_on_macos)
/// - 変える: executor, files, host, input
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
/// - 変える: executor, files, host, input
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
/// - 変える: host
/// - 失敗: 変えうる host — 実行の識別を取った後で止まる
pub fn spaces<H: Control, R: Region>(host: &mut H, region: R, limits: Limits) -> Result<Spaces<R>, End> {
    let (kernel, _) = Kernel::new(host.begin(), limits).map_err(Abort::from)?;
    Ok(Spaces::new(kernel, region)?)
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

impl Process {
    /// `spaces` に実行ファイルを置き、最初のスレッドを実行待ちにする。
    ///
    /// # 契約
    /// - 拒む: macOS が始めない実行ファイル、扱わない動的リンク、大きすぎる引数、kome の失敗と資源の上限なら `End`
    /// - 後: セグメントと始めのスタックを置き、入口から始まるスレッドを持つプロセス
    /// - 変える: spaces, files
    /// - 失敗: 変えうる spaces, files — 途中まで置いて止まる
    ///
    /// 篩型で絞らない: ずらす量はどの値でも (置けなければ kome が拒む)
    #[flux_rs::spec(fn<R, S>(&mut Spaces<R>, &mut Files<S>, &[u8], Contents, Options) -> Result<Process, End>)]
    pub fn load<R: Region, S: Store>(spaces: &mut Spaces<R>, files: &mut Files<S>, exe: &[u8], contents: Contents<'_>, options: Options) -> Result<Process, End> {
    let image = sake_macho::load(exe, options.slide).map_err(|refusal| match refusal {
        Refusal::Killed(_) => End::Signaled(Signal::Kill),
        Refusal::NotExecutable | Refusal::OtherProcessor | Refusal::BadTable => End::Refused(refusal),
    })?;
    let mut linked = if image.linker { Some(dynamic::link(exe, &image)?) } else { None };
    let process = spaces.create(AddrWidth::Bits64)?;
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
    let libc = linked.as_mut().map(|linked| Libc::new(linked.streams(), linked.input(), linked.messaging())).absent_with(Absent::Omitted, Libc::default);
    let (registers, pointer) = match linked {
        Some(linked) => linked.apply(&mut memory, files, &image, &contents, stack.pointer)?,
        None => (image.registers, stack.pointer),
    };
    let thread = memory.space.thread()?;
    Ok(Process { process, layout, thread, cpu: start(registers, image.entry, pointer), steps: 0, pipe: StandardPipe::default(), libc, pending: Pending::default() })
    }

    /// 画面を操作する呼ぶ側がいることにする。起動の後の `run` は `Waiting` で操作を待つ。AppKit を読み込まない
    /// プログラムは変わらない。
    pub const fn interact(&mut self) {
        if let Some(messaging) = self.libc.messaging_mut() {
            messaging.interact();
        }
    }

    /// 今の画面の木。
    #[must_use]
    pub fn scene(&self) -> Scene {
        self.libc.messaging().map(Messaging::scene).absent_default(Absent::Omitted)
    }

    /// 画面の木の番号 `serial` の部品を押す。
    ///
    /// # Errors
    ///
    /// 押せる部品でない。
    ///
    /// 篩型で絞らない: どの番号でも (無ければ断る)
    pub fn press(&mut self, serial: u32) -> Result<(), Refused> {
        self.libc.messaging_mut().ok_or(Refused::NotPressable)?.press(serial)
    }

    /// 入力先の欄に `units` を打つ。
    ///
    /// # Errors
    ///
    /// 入力先が無いか、打った文字の入る所が分からない。
    pub fn type_text(&mut self, units: &[u16]) -> Result<(), Refused> {
        self.libc.messaging_mut().ok_or(Refused::NoFocus)?.type_text(units)
    }

    /// 画面の木の番号 `serial` の欄の中身を `units` で置き換える。
    ///
    /// # Errors
    ///
    /// 欄でない。
    ///
    /// 篩型で絞らない: どの番号でも (欄でなければ断る)
    pub fn set_value(&mut self, serial: u32, units: &[u16]) -> Result<(), Refused> {
        self.libc.messaging_mut().ok_or(Refused::NotEditable)?.set_value(serial, units)
    }

    /// 実行した命令の数。
    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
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

impl Process {
    /// メモリ。
    const fn memory<'a, R: Region>(&'a mut self, spaces: &'a mut Spaces<R>) -> ProcessMemory<'a, R> {
        ProcessMemory { space: spaces.of(self.process), layout: &mut self.layout }
    }

    /// kome の知らせを処理し、実行権を一度借りて進める。
    ///
    /// # 契約
    /// - 後: 進めた結果。標準入力の読み出しで何も届いていなければ、状態を変えずに `Waiting` を返し、次の呼び出しで同じ呼び出しからやり直す
    /// - 変える: self, spaces, host, input, executor, files
    /// - 失敗: 変えうる self, spaces, host, input, executor, files — 途中まで処理して止まる
    pub fn step<R: Region, H: Clock + Console + Control, I: Input, X: WideExecutor<Cpu, Region = R, Exit = Exit>, S: Store>(&mut self, spaces: &mut Spaces<R>, host: &mut H, input: &mut I, executor: &mut X, files: &mut Files<S>, options: Options) -> Result<Progress, End> {
        let left = remaining(host, Spent { steps: self.steps, limit: options.step_limit })?;
        let exit = self.execute(spaces, host, executor, left)?;
        let end = match exit {
            Exit::Budget => return Ok(Progress::Ran),
            Exit::Syscall => {
                let mut service = Service { memory: ProcessMemory { space: spaces.of(self.process), layout: &mut self.layout }, files: &mut *files, host, input, pipe: &mut self.pipe, libc: &mut self.libc, pending: &mut self.pending };
                match service.call(&mut self.cpu)? {
                    Called::Continue => return self.resume(spaces),
                    Called::Wait => {
                        // (SYSCALL の 2 バイトを戻し、次に同じ呼び出しを行う)
                        self.cpu.rip = self.cpu.rip.wrapping_sub(2);
                        self.resume(spaces)?;
                        return Ok(Progress::Waiting);
                    }
                    Called::Exit(code) => End::Exited(code),
                    Called::Abort => End::Signaled(Signal::Abort),
                }
            }
            Exit::Fault(at) => {
                match self.memory(spaces).touch(files, at.addr.get(), wanted(at.access))? {
                    None => return self.resume(spaces),
                    Some(signal) => End::Signaled(signal),
                }
            }
            Exit::TimeStamp => {
                let now = host.now().nanos();
                self.cpu.set_reg(Reg::Rax, now & 0xFFFF_FFFF);
                self.cpu.set_reg(Reg::Rdx, now >> 32);
                self.cpu.rip = self.cpu.rip.wrapping_add(2);
                return self.resume(spaces);
            }
            Exit::Trap(trap) => trapped(trap),
            Exit::Unsupported(unsupported) => return Err(End::Unsupported(Unsupported::Instruction(unsupported))),
            Exit::Gate(_) => return Err(state("境界の無い実行が境界で止まった")),
        };
        files.set_now(stamp(host.wall()));
        self.memory(spaces).leave(files)?;
        spaces.of(self.process).finish()?;
        Ok(Progress::Over(end))
    }

    /// `left` 個までの命令を実行し、数える。
    #[flux_rs::spec(fn<R, H, X>(&mut Self, &mut Spaces<R>, &mut H, &mut X, u64) -> Result<Exit, End>)]
    fn execute<R: Region, H: Clock, X: WideExecutor<Cpu, Region = R, Exit = Exit>>(&mut self, spaces: &mut Spaces<R>, host: &mut H, executor: &mut X, left: u64) -> Result<Exit, End> {
        let cpu = &mut self.cpu;
        let ran = spaces.of(self.process).turn(self.thread, left, X::base, |memory, budget| {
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
    fn resume<R: Region>(&self, spaces: &mut Spaces<R>) -> Result<Progress, End> {
        spaces.of(self.process).resume(self.thread)?;
        Ok(Progress::Ran)
    }
}
