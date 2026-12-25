//! 実行統括: 実行ファイルを置き、kome から実行権を借りて命令を実行し、止まった理由ごとに処理する。
//!
//! 一つの実行は、一つの `Kernel` と、スレッドが一つの一つのプロセスを持つ。OS の番号や errno は知らない:
//! システムコールの割り込みは [`crate::calls`]、伸びるスタックは [`crate::mman`] に渡す。

use std::ffi::CString;

use kome::{Kernel, Limits, ProcessId, ThreadId};
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_process::abort::{Abort, remaining};
use sake_process::space::Spaces;

use crate::abi::Abi;
use crate::calls::{self, Loaded, Service};
use crate::disk::Disk;
use crate::elf::{self, ElfError, Image};
use crate::end::{End, Signal, Unsupported, state};
use crate::input::Input;
use crate::machine::{Machine, Stop};
use crate::mman::{Layout, ProcessMemory};
use crate::signals::{Fate, Signals};
use crate::stack::{self, Contents, Room};
use crate::thread::Thread;

/// 実行の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 実行する命令の数の上限。
    pub step_limit: u64,
    /// kome の資源の上限。
    pub limits: Limits,
    /// mmap で置ける最も低い番地 (vm.mmap_min_addr)。無ければ [`Abi::lowest`]。
    pub lowest: Option<u64>,
}

impl Default for Options {
    /// マッピングの数は Linux の既定 (vm.max_map_count) と同じ。
    fn default() -> Options {
        Options { step_limit: 1_000_000_000, limits: Limits::DEFAULT.with_mappings(65_530).with_backings(65_530), lowest: None }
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

/// 動いている一つのプロセス。
struct Process<M: Machine> {
    spaces: Spaces<M::Region>,
    placed: Placed<M::Cpu>,
    own: Thread,
    machine: M,
    signals: Signals,
    steps: u64,
}

/// 置いた実行ファイルと、それを動かすスレッド。
struct Placed<C> {
    cpu: C,
    process: ProcessId,
    layout: Layout,
    thread: ThreadId,
}

/// `disk` の動いているプログラムを、`machine` の CPU で、`contents` の引数と環境で、終わるまで実行する。
///
/// # 契約
/// - 後: 終わるまで実行した結果。同じ実行ファイル・引数・入力なら、出力と終わり方は Linux と同じ @test(sort_orders_like_linux) @test(sake-linux::arm64 arm64::programs_end_like_linux)
/// - 変える: disk, host, input
pub fn run<H: Clock + Console + Control, I: Input, S: Store, M: Machine>(host: &mut H, input: &mut I, disk: &mut Disk<S>, machine: M, contents: Contents<'_>, options: Options) -> Outcome {
    let mut process = match load(host, input, disk, machine, contents, options) {
        Ok(process) => process,
        Err(end) => return Outcome { end, steps: 0, peak_guest_bytes: 0 },
    };
    let end = loop {
        match process.advance(host, input, disk, options) {
            Ok(None) => {}
            Ok(Some(end)) | Err(end) => break end,
        }
    };
    Outcome { end, steps: process.steps, peak_guest_bytes: process.spaces.peak_bytes() }
}

/// 動いているプログラムを置き、最初のスレッドを実行待ちにする。
fn load<H: Control, I: Input, S: Store, M: Machine>(host: &mut H, input: &mut I, disk: &mut Disk<S>, mut machine: M, contents: Contents<'_>, options: Options) -> Result<Process<M>, End> {
    let program = disk.files.program().ok_or(state("動かすプログラムが無い"))?;
    let exe = disk.files.code(&program).map_err(|_| state("動かすプログラムの内容を読めない"))?;
    let image = elf::parse(&exe, M::ABI).map_err(|error| match error {
        ElfError::Unsupported(feature) => End::Unsupported(Unsupported::Image(feature)),
        ElfError::Malformed(malformed) => End::BadImage(malformed),
    })?;
    if !Room::holds(contents) {
        return Err(End::ArgumentsTooLong);
    }
    let (kernel, _) = Kernel::new(host.begin(), options.limits).map_err(Abort::from)?;
    let mut spaces = Spaces::new(kernel, machine.begin())?;
    let placed = place(&mut spaces, input, &machine, &image, contents, options)?;
    Ok(Process { spaces, placed, own: Thread::new(contents.path, contents.identity), machine, signals: Signals::default(), steps: 0 })
}

/// 新しいアドレス空間に `image` と最初のスタックを置き、入口から始まる実行待ちのスレッドを作る。
///
/// # 契約
/// - 前: 引数と環境は [`Room`] に収まる @caller
/// - 拒む: スタックと重なる実行ファイル、乱数を作れないホスト、kome の失敗と資源の上限なら `End`
/// - 後: 区画と最初のスタックだけがある空間と、そのスレッドと、入口から始まる CPU の状態 @test(running_programs_match_linux)
/// - 変える: input, spaces
/// - 失敗: 変えうる input, spaces — 途中まで置いて止まる
fn place<I: Input, M: Machine>(spaces: &mut Spaces<M::Region>, input: &mut I, machine: &M, image: &Image, contents: Contents<'_>, options: Options) -> Result<Placed<M::Cpu>, End> {
    let abi: Abi = M::ABI;
    let mut random = [0; 16];
    input.random(&mut random).map_err(End::Host)?;
    let stack = stack::initial(abi, image, contents, machine.features(), random).ok_or(End::ArgumentsTooLong)?;
    let process = spaces.create(abi.width())?;
    let mut layout = Layout::new(abi, image, options.lowest.unwrap_or(abi.lowest()));
    let mut memory = ProcessMemory { space: spaces.of(process), layout: &mut layout };
    memory.place_image(&image.segments)?;
    memory.place_stack(&stack, image.stack)?;
    let thread = memory.space.thread()?;
    let cpu = M::start(image.entry, stack.pointer)?;
    Ok(Placed { cpu, process, layout, thread })
}

impl<M: Machine> Process<M> {
    /// kome の知らせを処理し、実行権を一度借りて進める。
    fn advance<H: Clock + Console + Control, I: Input, S: Store>(&mut self, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options) -> Result<Option<End>, End> {
        let left = remaining(host, self.steps, options.step_limit)?;
        let mut memory = ProcessMemory { space: self.spaces.of(self.placed.process), layout: &mut self.placed.layout };
        let (stop, steps) = self.machine.turn(&mut self.placed.cpu, &mut memory, self.placed.thread, host, left)?;
        self.steps = self.steps.saturating_add(steps);
        let end = match stop {
            Stop::Budget => return Ok(None),
            Stop::Resume => return self.resume(),
            Stop::Call(request) => {
                let outcome = match M::own_call(&mut self.placed.cpu, &mut memory, &request) {
                    Ok(None) => Service { abi: M::ABI, memory, host, input, disk, thread: &mut self.own, signals: &mut self.signals }.call(&request)?,
                    Ok(Some(value)) => calls::Outcome::Answer(value),
                    Err(failure) => calls::settle(request.number, Err(failure))?,
                };
                match outcome {
                    calls::Outcome::Answer(value) => {
                        M::answer(&mut self.placed.cpu, value);
                        M::returned(&mut self.placed.cpu);
                        return self.resume();
                    }
                    calls::Outcome::Exit(code) => End::Exited(code),
                    calls::Outcome::Killed(signal) => End::Signaled(signal),
                    calls::Outcome::Execute(loaded) => {
                        self.replace(input, *loaded, options)?;
                        return Ok(None);
                    }
                }
            }
            Stop::Fault { at, access } => {
                if memory.touch(at, access)? {
                    M::returned(&mut self.placed.cpu);
                    return self.resume();
                }
                self.failed(Signal::Segmentation)?
            }
            Stop::Failed(signal) => self.failed(signal)?,
        };
        self.spaces.of(self.placed.process).finish()?;
        Ok(Some(end))
    }

    /// 実行するファイルを入れ替える。
    ///
    /// # 契約
    /// - 拒む: 新しい空間を作れなければ `End`
    /// - 後: 前の空間は無く、新しい空間のスレッドが入口から始まるのを待っている @test(running_programs_match_linux)
    /// - 変える: input, self
    /// - 失敗: 変えうる input, self — 前の空間を放した後で止まる
    /// - 順序: 前の空間を放してから新しい空間を作る (同時に置くバイト数を増やさない)
    fn replace<I: Input>(&mut self, input: &mut I, loaded: Loaded, options: Options) -> Result<(), End> {
        let Loaded { image, path, arguments, environment } = loaded;
        self.spaces.of(self.placed.process).finish()?;
        let arguments: Vec<_> = arguments.iter().map(CString::as_c_str).collect();
        let environment: Vec<_> = environment.iter().map(CString::as_c_str).collect();
        let contents = Contents { path: &path, arguments: &arguments, environment: &environment, identity: self.own.identity() };
        self.placed = place(&mut self.spaces, input, &self.machine, &image, contents, options)?;
        Ok(())
    }

    /// 命令の失敗のシグナル `signal` での終わり方。
    ///
    /// # 契約
    /// - 拒む: ゲストの関数が処理するなら `Unsupported::Handler`
    /// - 後: シグナルでの終わり @test(faults_end_with_the_same_signal_as_linux) @test(signal_calls_match_linux)
    fn failed(&self, signal: Signal) -> Result<End, End> {
        match self.signals.fate(signal) {
            Fate::Ends => Ok(End::Signaled(signal)),
            Fate::Handled => Err(End::Unsupported(Unsupported::Handler { pc: M::pc(&self.placed.cpu), signal })),
        }
    }

    /// 処理を終えたスレッドを実行待ちへ戻す。
    fn resume(&mut self) -> Result<Option<End>, End> {
        self.spaces.of(self.placed.process).resume(self.placed.thread)?;
        Ok(None)
    }
}
