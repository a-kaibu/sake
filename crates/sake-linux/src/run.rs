//! 実行統括: 実行ファイルを置き、kome から実行権を借りて命令を実行し、止まった理由ごとに処理する。
//!
//! 一つの実行は、一つの `Kernel` と、スレッドが一つの一つのプロセスを持つ。OS の番号や errno は知らない:
//! システムコールの割り込みは [`crate::calls`]、伸びるスタックは [`crate::mman`] に渡す。

use kome::{Kernel, Limits, ThreadId};
use sake::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_process::abort::{Abort, remaining};
use sake_process::space::Space;

use crate::abi::Abi;
use crate::calls::{self, Service};
use crate::disk::Disk;
use crate::elf::{self, ElfError};
use crate::end::{End, Signal, Unsupported};
use crate::input::Input;
use crate::machine::{Machine, Stop};
use crate::mman::ProcessMemory;
use crate::signals::{Fate, Signals};
use crate::stack::{self, Contents};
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
    memory: ProcessMemory<M::Region>,
    thread: ThreadId,
    own: Thread,
    machine: M,
    signals: Signals,
    steps: u64,
}

/// 実行ファイル `exe` を、`machine` の CPU で、`contents` の引数と環境で、終わるまで実行する。
///
/// # 契約
/// - 後: 終わるまで実行した結果。同じ実行ファイル・引数・入力なら、出力と終わり方は Linux と同じ @test(sort_orders_like_linux) @test(sake-linux::arm64 arm64::programs_end_like_linux)
/// - 変える: disk, host, input
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn<H, I, S, M>(&mut H, &mut I, &mut Disk<S>, M, &[u8], Contents, Options) -> Outcome)]
pub fn run<H: Clock + Console + Control, I: Input, S: Store, M: Machine>(host: &mut H, input: &mut I, disk: &mut Disk<S>, machine: M, exe: &[u8], contents: Contents<'_>, options: Options) -> Outcome {
    let mut process = match load(host, input, machine, exe, contents, options) {
        Ok(process) => process,
        Err(end) => return Outcome { end, steps: 0, peak_guest_bytes: 0 },
    };
    let end = loop {
        match process.advance(host, input, disk, options) {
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
#[flux_rs::spec(fn<H, I, M>(&mut H, &mut I, M, &[u8], Contents, Options) -> Result<Process<M>, End>)]
fn load<H: Control, I: Input, M: Machine>(host: &mut H, input: &mut I, mut machine: M, exe: &[u8], contents: Contents<'_>, options: Options) -> Result<Process<M>, End> {
    let abi: Abi = M::ABI;
    let image = elf::parse(exe, abi).map_err(|error| match error {
        ElfError::Unsupported(feature) => End::Unsupported(Unsupported::Image(feature)),
        ElfError::Malformed(malformed) => End::BadImage(malformed),
    })?;
    let mut random = [0; 16];
    input.random(&mut random).map_err(End::Host)?;
    let stack = stack::initial(abi, &image, contents, machine.features(), random).ok_or(End::ArgumentsTooLong)?;
    let (kernel, _) = Kernel::new(host.begin(), options.limits).map_err(Abort::from)?;
    let (mark, entry) = (image.stack, image.entry);
    let space = Space::new(kernel, abi.width(), machine.begin())?;
    let mut memory = ProcessMemory::new(abi, space, image, options.lowest.unwrap_or(abi.lowest()))?;
    memory.place_stack(&stack, mark)?;
    let thread = memory.space.thread()?;
    machine.start(entry, stack.pointer)?;
    Ok(Process { memory, thread, own: Thread::new(contents.path, contents.identity), machine, signals: Signals::default(), steps: 0 })
}

impl<M: Machine> Process<M> {
    /// kome の知らせを処理し、実行権を一度借りて進める。
    ///
    /// # 契約
    /// - 拒む: 扱わないもの、ホストか kome の失敗なら `End`
    /// - 後: プロセスが終わっていればその終わり方、続くなら `None`
    /// - 変える: host, self
    /// - 失敗: 変えうる host, self — 進める途中で止まる
    fn advance<H: Clock + Console + Control, I: Input, S: Store>(&mut self, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options) -> Result<Option<End>, End> {
        let left = remaining(host, self.steps, options.step_limit)?;
        let (stop, steps) = self.machine.turn(&mut self.memory, host, left)?;
        self.steps = self.steps.saturating_add(steps);
        let end = match stop {
            Stop::Budget => return Ok(None),
            Stop::Resume => return self.resume(),
            Stop::Call(request) => {
                let outcome = match self.machine.own_call(&mut self.memory, &request) {
                    Ok(None) => Service { abi: M::ABI, memory: &mut self.memory, host, input, disk, thread: &mut self.own, signals: &mut self.signals }.call(&request)?,
                    Ok(Some(value)) => calls::Outcome::Answer(value),
                    Err(failure) => calls::settle(request.number, Err(failure))?,
                };
                match outcome {
                    calls::Outcome::Answer(value) => {
                        self.machine.answer(value);
                        self.machine.returned();
                        return self.resume();
                    }
                    calls::Outcome::Exit(code) => End::Exited(code),
                    calls::Outcome::Killed(signal) => End::Signaled(signal),
                }
            }
            Stop::Fault { at, access } => {
                if self.memory.touch(at, access)? {
                    self.machine.returned();
                    return self.resume();
                }
                self.failed(Signal::Segmentation)?
            }
            Stop::Failed(signal) => self.failed(signal)?,
        };
        self.memory.space.finish()?;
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
            Fate::Handled => Err(End::Unsupported(Unsupported::Handler { pc: self.machine.pc(), signal })),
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
        self.memory.space.resume(self.thread)?;
        Ok(None)
    }
}
