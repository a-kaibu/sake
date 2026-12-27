//! 実行統括: 実行ファイルを置き、kome から実行権を借りて命令を実行し、止まった理由ごとに処理する。
//!
//! 一つの実行は、スレッドが一つずつの幾つかのプロセスを持つ。`Kernel` は呼ぶ側の [`Spaces`] が持つので、他の実行と一つのカーネルを分け合える。
//!順番は番号の順に回し、同じ入力なら同じ順に進む。
//! システムコールの割り込みは [`crate::calls`]、伸びるスタックは [`crate::mman`] に渡し、プロセスを写す・待つ・終える所だけを受け持つ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::ffi::CString;

use kome::{Kernel, Limits, ProcessId};
use sake_core::host::{Clock, Console, Control, StorageError};
use sake_mem::guest::len64;
use sake_files::SocketLink;
use sake_files::store::Store;
use sake_files::{Fixed, Told, Transport};
use sake_process::abort::{Spent, Abort, remaining};
use sake_process::space::Spaces;

use sake_cpu::alu::low32;

use crate::abi::Abi;
use crate::calls::time::since_1970;
use sake_linux_core::netlink;
use sake_linux_core::futex::Order;
use crate::calls::{self, Kind, Futexes, smallest_stack, ToldRead, Interruption, Await, JobCall, Loaded, Request, SchedulerCall, Sending, Service, Sharing, Spawn};
use crate::disk::Disk;
use crate::elf::{ElfError, Malformed};
use crate::program::{self, Unreadable};
use crate::groups::{self, Member, Recipient};
use sake_linux_core::jobcontrol;
use sake_linux_core::robust;
use sake_linux_core::futex::{Key, Wake};
use sake_linux_core::net;
use sake_linux_core::system::{self, Counted, Load, Passed, System, Usage, Words};
use sake_process::space::PAGE_BYTES;
use sake_linux_core::affinity;
use sake_linux_core::cmdline;
use sake_linux_core::cpuinfo;
use sake_linux_core::waiting::{self, Found};
use sake_linux_core::priority::{self, Holder, Niceness, Which};
use sake_linux_core::stat::{self, Activity, Life, Status};
use sake_linux_core::status::{self, Report};
use sake_linux_core::volume;
use sake_linux_core::schedule::{self, Exit, Idle, Reap};
use crate::stack::Identity;
use crate::end::{Case, End, Signal, Unsupported, state};
use crate::input::{Input, Span};
use crate::machine::{Delivered, Machine, Resumed, Return, Stop};
use crate::mman::{MACHINE_MEMORY, Layout, ProcessMemory, Waits};
use crate::errno::Errno;
use crate::signals::{Cause, Change, Due, ProcessSignals, Queue, Sent, Signals, Standing};
use crate::stack::{self, Contents, Room};
use crate::thread::{ProcessState, Thread};
use crate::usage::{TICK_NANOS, Usage as Used};

mod table;
use table::{Lease, Leaving, Pending, Placed, Run, Slot, Strand, Table, Task, View, Zombie};

/// 実行の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 実行する命令の数の上限。
    pub step_limit: u64,
    /// kome の資源の上限。
    pub limits: Limits,
    /// mmap で置ける最も低い番地 (vm.mmap_min_addr)。無ければ [`Abi::lowest`]。
    pub lowest: Option<u64>,
    /// 順番を替えるまでに、一つのプロセスが実行する命令の数 (0 は 1 と同じ)。
    pub slice: u64,
    /// 標準入力かホストの相手 (`Files::host_listen`) を待つときに、ホストで待たずに呼ぶ側へ戻る ([`Progress::Waiting`])。
    /// 同じ順番の中に、他の実行かホストの相手があるときに真にする。
    pub yields: bool,
    /// futex の同じ列の待ち手を起こす順。
    pub order: Order,
    /// 順番を替えるときに、次に進めるスレッドを選ぶ順。[`Order::Arrival`] は番号の順に回す。
    pub turns: Order,
}

impl Default for Options {
    /// マッピングの数は Linux の既定 (vm.max_map_count) と同じ。
    fn default() -> Options {
        Options { step_limit: 1_000_000_000, limits: Limits::DEFAULT.with_mappings(65_530).with_backings(65_530), lowest: None, slice: SLICE, yields: false, order: Order::Arrival, turns: Order::Arrival }
    }
}

/// 一回の実行権で進めた結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// 続けられる。
    Ran,
    /// 全てのプロセスが待っていて、標準入力が届くか終わるか、ホストの相手が答えるまで進めない ([`Options::yields`] のときだけ)。
    Waiting,
    /// 全てのプロセスが終わった。値は始めのプロセスの終わり方。
    Over(End),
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

/// ホストの時計の読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Clocks {
    /// 起動からの時間 (ナノ秒)。
    uptime: u64,
    /// 起動した時刻 (1970 年からの秒)。
    booted: u64,
}

/// `host` の今の時計。
fn clocks<H: Clock>(host: &mut H) -> Clocks {
    let uptime = host.now().nanos();
    let booted = since_1970(host.wall()).seconds.saturating_sub(uptime / 1_000_000_000);
    Clocks { uptime, booted }
}

/// アドレス空間の内容と、空間ごとの区画。同じ空間を使うプロセスは、同じ区画を見る。
struct Memories<'a, R> {
    spaces: &'a mut Spaces<R>,
    layouts: &'a mut BTreeMap<ProcessId, Layout>,
}

impl<R: sake_guestmem::region::Region> Memories<'_, R> {
    /// 空間 `process` のメモリ。
    fn of(&mut self, process: ProcessId) -> Result<ProcessMemory<'_, R>, End> {
        let layout = self.layouts.get_mut(&process).ok_or(state("区画の無いアドレス空間"))?;
        Ok(ProcessMemory { space: self.spaces.of(process), layout })
    }

    /// 空間 `process` を、その区画と一緒に手放す。
    fn finish(&mut self, process: ProcessId) -> Result<(), End> {
        self.layouts.remove(&process);
        Ok(self.spaces.of(process).finish()?)
    }
}

/// 一回の実行権で進めた結果。
enum Step {
    /// 続けられる。
    Again,
    /// 子の終わりを待つ。
    Wait(Await),
    /// 作った子がメモリを手放すのを待つ。
    Suspend,
    /// 他のプロセスが進んでから、呼び出しを続ける。
    Block(Pending),
    /// プロセスが終わった。
    Over(End),
    /// スレッドがこの終了コードで終わった。
    Left(u8),
    /// このシグナルで止まった。
    Halt(Signal),
}

/// シグナルを送れない理由の、扱わない使い方。
const fn unsendable(refused: schedule::Refused) -> Case {
    match refused {
        schedule::Refused::KillWaiter => Case::KillWaiter,
    }
}

/// `siginfo_t` のバイト数。
const SIGNAL_INFORMATION: u64 = 128;

/// 一度の順番の命令の数の既定。
const SLICE: u64 = 100_000;

/// 一つの実行の、全てのプロセス。
pub struct Processes<M: Machine> {
    machine: M,
    tasks: Table<M::Cpu>,
    /// アドレス空間ごとの区画。
    layouts: BTreeMap<ProcessId, Layout>,
    /// futex の待ちの列。
    futexes: Futexes,
    /// 次に進めるスレッドを選ぶ順。
    turns: Order,
    /// これまでに作った番地の使い方の数。次の通し番号になる。
    serials: u32,
    /// 順番の来ているプロセスの番号。
    running: u32,
    /// 順番が来てから実行した命令の数。
    used: u64,
    /// 始めのプロセスの番号。
    first: u32,
    /// 始めのプロセスの親 (実行の外)。グループの判断にだけ現れる。
    outer: Member,
    /// 次に写すプロセスの番号。
    next: u32,
    /// 始めのプロセスの終わり方。
    ended: Option<End>,
    /// 負荷の平均。
    load: Load,
    /// 全てのプロセスが CPU を使った時間の和 (終わったものも)。
    busy: u64,
    /// そのうち、nice 値が正のプロセスの時間。
    niced: u64,
    /// プロセスに順番を渡した回数。
    switches: u64,
    /// 始めたプロセスの数。
    spawned: u64,
    steps: u64,
}

/// `disk` の動いているプログラムを、`machine` の CPU で、`contents` の引数と環境で、全てのプロセスが終わるまで実行する。終わり方は始めのプロセスのもの。
///
/// # 契約
/// - 後: 終わるまで実行した結果。同じ実行ファイル・引数・入力なら、出力と終わり方は Linux と同じ @test(sort_orders_like_linux) @test(processes_behave_like_linux) @test(sake-linux::arm64 arm64::programs_end_like_linux)
pub fn run<H: Clock + Console + Control, I: Input, S: Store, M: Machine>(host: &mut H, input: &mut I, disk: &mut Disk<S>, machine: M, contents: Contents<'_>, options: Options) -> Outcome {
    // (yields が偽なら、待つのは中で済む)
    run_between(host, input, disk, machine, contents, options, |_, _, _, _| Ok(()))
}

/// [`run`] と同じに実行しながら、区切りごとに `between` を呼ぶ。`between` は機械の外との通信 ([`Disk::wire`]) を運び、
/// 進みが [`Progress::Waiting`] なら、進めるものができるか少し経つまで待つ。
///
/// # 契約
/// - 拒む: `between` の失敗は、実行を止める終わり方にする
/// - 後: 終わるまで実行した結果 @test(sake-linux::run a_connection_leaves_the_machine_through_the_caller)
pub fn run_between<H: Clock + Console + Control, I: Input, S: Store, M: Machine>(host: &mut H, input: &mut I, disk: &mut Disk<S>, mut machine: M, contents: Contents<'_>, options: Options, mut between: impl FnMut(&mut H, &mut I, &mut Disk<S>, &Progress) -> Result<(), sake_files::Failure>) -> Outcome {
    let mut spaces = match spaces(host, machine.begin(), options.limits) {
        Ok(spaces) => spaces,
        Err(end) => return Outcome { end, steps: 0, peak_guest_bytes: 0 },
    };
    let mut processes = match Processes::load(&mut spaces, host, input, disk, machine, contents, options) {
        Ok(processes) => processes,
        Err(end) => return Outcome { end, steps: 0, peak_guest_bytes: 0 },
    };
    let end = loop {
        let progress = match processes.advance(&mut spaces, host, input, disk, options) {
            Ok(progress) => progress,
            Err(end) => break end,
        };
        if let Err(failure) = between(host, input, disk, &progress) {
            break broken(failure);
        }
        if let Progress::Over(end) = progress {
            break end;
        }
    };
    Outcome { end, steps: processes.steps(), peak_guest_bytes: spaces.peak_bytes() }
}

/// 新しいカーネルの、まだプロセスの無い空間。
///
/// # 契約
/// - 拒む: kome の失敗と資源の上限なら `End`
/// - 後: プロセスの無い空間
/// - 失敗: 変えうる host — 実行の識別を取った後で止まる
pub fn spaces<H: Control, R: sake_guestmem::region::Region>(host: &mut H, region: R, limits: Limits) -> Result<Spaces<R>, End> {
    let (kernel, _) = Kernel::new(host.begin(), limits).map_err(Abort::from)?;
    Ok(Spaces::new(kernel, region)?)
}

impl<M: Machine> Processes<M> {
    /// 動いているプログラムを `spaces` に置き、最初のスレッドを実行待ちにする。
        ///
        /// # 契約
        /// - 拒む: 扱わない実行ファイル、大きすぎる引数、kome の失敗と資源の上限なら `End`
        /// - 後: 実行待ちのプロセスが一つ
        /// - 失敗: 変えうる spaces, host, input, disk — 途中まで置いて止まる
    pub fn load<H: Clock, I: Input, S: Store>(spaces: &mut Spaces<M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, machine: M, contents: Contents<'_>, options: Options) -> Result<Processes<M>, End> {
        let program = disk.files.program().ok_or(state("動かすプログラムが無い"))?;
        let exe = disk.files.code(&program).map_err(broken)?;
        let loaded = program::read(&mut disk.files, &program, &exe, M::ABI).map_err(|error| match error {
            Unreadable::Program(ElfError::Unsupported(feature)) | Unreadable::Interpreter(ElfError::Unsupported(feature)) => End::Unsupported(Unsupported::Image(feature)),
            Unreadable::Program(ElfError::Malformed(malformed)) => End::BadImage(malformed),
            // (置き場所の失敗は、ゲストの実行ファイルの誤りにしない)
            Unreadable::Open(failure @ (sake_files::Failure::Refused(sake_files::Refusal::Io | sake_files::Refusal::NoSpace) | sake_files::Failure::Broken(_))) => broken(failure),
            Unreadable::Open(_) | Unreadable::Interpreter(ElfError::Malformed(_)) => End::BadImage(Malformed::Interpreter),
        })?;
        if !Room::holds(contents) {
            return Err(End::ArgumentsTooLong);
        }
        let mut layouts = BTreeMap::new();
        let placed = place(&mut Memories { spaces, layouts: &mut layouts }, input, &machine, loaded, contents, (options, 0))?;
        let first = contents.identity.process;
        let own = Thread::new(contents.path, contents.identity);
        let mut process = ProcessState::new(contents.identity);
        process.started = host.now().nanos();
        let load = Load::new(process.started);
        let tasks = Table::of(first, process, Strand { placed, own, signals: Signals::default(), lease: Lease::Own });
        Ok(Processes { machine, tasks, layouts, futexes: Futexes::new(options.order), turns: options.turns, serials: 1, running: first, used: 0, first, outer: outer(contents.identity), next: first.saturating_add(1), ended: None, load, busy: 0, niced: 0, switches: 0, spawned: 1, steps: 0 })
    }

    /// 次の番地の使い方の通し番号。
    fn serial(&mut self) -> Result<u32, End> {
        let serial = self.serials;
        self.serials = serial.checked_add(1).ok_or(state("番地の使い方の通し番号が尽きた"))?;
        Ok(serial)
    }

    /// 実行した命令の数。
    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }
}

/// 始めのプロセスの親を、グループの判断に現れる一つのプロセスにする。始めのプロセスがグループ (セッション) の長なら、親は別のグループに居る。
const fn outer(first: Identity) -> Member {
    let process = first.parent;
    let group = if first.process_group == first.process { process } else { first.process_group };
    let session = if first.session == first.process { process } else { first.session };
    Member { process, parent: 0, group, session, executed: true }
}

/// 新しいアドレス空間に `program` と最初のスタックを置き、入口から始まる実行待ちのスレッドを作る。
///
/// # 契約
/// - 前: 引数と環境は [`Room`] に収まる @caller
/// - 拒む: スタックと重なる実行ファイル、乱数を作れないホスト、kome の失敗と資源の上限なら `End`
/// - 後: 区画と最初のスタックだけがある空間と、そのスレッドと、入口から始まる CPU の状態 @test(running_programs_match_linux)
/// - 失敗: 変えうる input, memories — 途中まで置いて止まる
fn place<I: Input, M: Machine>(memories: &mut Memories<'_, M::Region>, input: &mut I, machine: &M, loaded: program::Read, contents: Contents<'_>, (options, serial): (Options, u32)) -> Result<Placed<M::Cpu>, End> {
    let abi: Abi = M::ABI;
    let mut random = [0; 16];
    input.random(&mut random).map_err(End::Host)?;
    let process = memories.spaces.create(abi.width())?;
    memories.layouts.insert(process, Layout::new(abi, options.lowest.absent(Absent::Omitted, abi.lowest()), serial));
    let mut memory = memories.of(process)?;
    let (start, mark) = memory.place_program(loaded.program, loaded.sources)?;
    let stack = stack::initial(abi, start, contents, machine.features(), random).ok_or(End::ArgumentsTooLong)?;
    memory.place_stack(&stack, mark)?;
    let thread = memory.space.thread()?;
    let cpu = M::start(start.first, stack.pointer)?;
    Ok(Placed { cpu, process, thread })
}

impl<M: Machine> Processes<M> {
    /// kome の知らせを処理し、順番の来ているプロセスの実行権を一度借りて進める。
    ///
    /// # 契約
    /// - 後: 進めた結果。`Waiting` は [`Options::yields`] のときだけ
    /// - 失敗: 変えうる self, spaces, host, input, disk — 途中まで処理して止まる
    pub fn advance<H: Clock + Console + Control, I: Input, S: Store>(&mut self, spaces: &mut Spaces<M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options) -> Result<Progress, End> {
        let mut layouts = std::mem::take(&mut self.layouts);
        let progress = self.turn(&mut Memories { spaces, layouts: &mut layouts }, host, input, disk, options);
        self.layouts = layouts;
        progress
    }

    /// [`Processes::advance`] の中身。区画は `self` の外に置いて、`self` と別に借りる。
    fn turn<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options) -> Result<Progress, End> {
        let pid = self.running;
        // (入力を待って戻った後は、順番の来ているプロセスが無い)
        if !self.tasks.thread(pid).is_some_and(|(_, entry)| entry.run == Run::Ready) {
            return self.schedule(memories, host, input, disk, options, pid);
        }
        let Some((mut task, Run::Ready)) = self.tasks.take(pid) else {
            return Err(state("順番の来たプロセスが進められない"));
        };
        let slice = task.own.niceness.slice(options.slice);
        let left = remaining(host, Spent { steps: self.steps, limit: options.step_limit })?.min(slice.saturating_sub(self.used).max(1));
        match self.step(memories, &mut task, host, input, disk, (options, left))? {
            Step::Again => {
                if self.used >= slice && self.tasks.count(|run, _| run == Run::Ready) > 0 {
                    task.spend(Used { involuntary: 1, ..Used::default() });
                }
                self.tasks.put(task, Run::Ready);
                if self.used < slice {
                    return Ok(Progress::Ran);
                }
            }
            Step::Wait(wanted) => {
                task.spend(Used { voluntary: 1, ..Used::default() });
                self.tasks.put(task, Run::Waiting(wanted));
            }
            Step::Suspend => {
                task.spend(Used { voluntary: 1, ..Used::default() });
                self.tasks.put(task, Run::Suspended);
            }
            Step::Block(pending) => {
                task.spend(Used { voluntary: 1, ..Used::default() });
                self.tasks.put(task, Run::Blocked(pending));
            }
            Step::Over(end) => {
                let process = task.process.number();
                self.over(memories, disk, process, task, end)?;
            }
            Step::Halt(signal) => self.halt(task, signal),
            Step::Left(code) => self.left(memories, disk, task, code)?,
        }
        self.schedule(memories, host, input, disk, options, pid)
    }

    /// `task` を、`left` 個までの命令と、そこで止まった理由の処理だけ進める。
    fn step<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, host: &mut H, input: &mut I, disk: &mut Disk<S>, (options, left): (Options, u64)) -> Result<Step, End> {
        // (カーネルから命令へ戻る前に、残っているシグナルを配る)
        while let Some(due) = task.signals.due(&mut task.process.handlers) {
            match due {
                Due::Ends(signal) => return Ok(Step::Over(End::Signaled(signal))),
                Due::Stops(signal) => {
                    if !self.discards_stop(task, signal) {
                        return Ok(Step::Halt(signal));
                    }
                }
                Due::Catch(signal, cause) => {
                    if let Some(end) = Self::signalled(memories, task, signal, Some(cause))? {
                        return Ok(Step::Over(end));
                    }
                }
            }
        }
        let mut memory = memories.of(task.placed.process)?;
        let before = host.now().nanos();
        let (stop, steps) = self.machine.turn(&mut task.placed.cpu, &mut memory, task.placed.thread, host, left)?;
        let ran = host.now().nanos().saturating_sub(before);
        task.spend(Used { time: ran, ..Used::default() });
        self.busy = self.busy.saturating_add(ran);
        if task.own.niceness > Niceness::default() {
            self.niced = self.niced.saturating_add(ran);
        }
        self.steps = self.steps.saturating_add(steps);
        self.used = self.used.saturating_add(steps);
        match stop {
            Stop::Budget => Ok(Step::Again),
            Stop::Resume => Self::resume(memories, task),
            Stop::Call(request) => self.call(memories, task, host, input, disk, (options, request, None)),
            Stop::Fault { at, access } => {
                if memory.touch(at, access)? {
                    task.spend(Used { faults: 1, ..Used::default() });
                    M::returned(&mut task.placed.cpu);
                    return Self::resume(memories, task);
                }
                M::faulted(&mut task.placed.cpu, &mut memory, at, access)?;
                let signal = if memory.past_file(at, access) { Signal::BUS } else { Signal::SEGMENTATION };
                Self::failed(memories, task, signal)
            }
            Stop::Failed(signal) => Self::failed(memories, task, signal),
        }
    }

    /// 命令の失敗のシグナル `signal` を配って、実行を続けるか終える。
    fn failed(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, signal: Signal) -> Result<Step, End> {
        match Self::signalled(memories, task, signal, None)? {
            Some(end) => Ok(Step::Over(end)),
            None => Self::resume(memories, task),
        }
    }

    /// シグナル `signal` をゲストの関数へ配る。`cause` は送られた原因で、`None` は直前の命令の例外。終わるなら、その終わり方。
    ///
    /// # 契約
    /// - 拒む: この CPU で移れない関数なら `Unsupported::Handler`
    /// - 後: ゲストの関数が受けるなら、次に実行するのは関数。受けないなら、シグナルでの終わり。枠を置けなければ SIGSEGV を配る @test(handlers_run_like_linux) @test(faults_end_with_the_same_signal_as_linux)
    /// - 失敗: 変えうる memories, task — 枠の一部を書いた後で終わる
    fn signalled(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, mut signal: Signal, mut cause: Option<Cause>) -> Result<Option<End>, End> {
        loop {
            let Some(caught) = task.signals.catch(&mut task.process.handlers, signal) else { return Ok(Some(End::Signaled(signal))) };
            let mut memory = memories.of(task.placed.process)?;
            match M::deliver(&mut task.placed.cpu, &mut memory, &caught, cause)? {
                Delivered::Entered => {
                    task.signals.entered(&caught);
                    M::returned(&mut task.placed.cpu);
                    return Ok(None);
                }
                Delivered::Overflowed => {
                    if signal == Signal::SEGMENTATION {
                        task.process.handlers.surrender(signal);
                    }
                    // (カーネルが送る SIGSEGV は SI_KERNEL)
                    (signal, cause) = (Signal::SEGMENTATION, Some(Cause::Fault { code: 0x80, address: 0 }));
                }
                Delivered::Refused => return Err(End::Unsupported(Unsupported::Handler { pc: M::pc(&task.placed.cpu), signal })),
            }
        }
    }

    /// 待っている呼び出しを、届いたシグナルが中断する。`restartable` はやり直せる呼び出しか、`otherwise` は中断の答え。
    ///
    /// # 契約
    /// - 後: 動作が `SA_RESTART` でやり直せる呼び出しは、戻ったらもう一度行う。他は `otherwise` を答える。どちらも実行待ち @test(handlers_run_like_linux)
    fn interrupted(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, restarts: bool, otherwise: Interruption) -> Result<Step, End> {
        match otherwise {
            Interruption::Restartable if restarts => M::restart(&mut task.placed.cpu),
            Interruption::Restartable => M::answer(&mut task.placed.cpu, failure(Errno::Interrupted)),
            Interruption::Answer(value) => M::answer(&mut task.placed.cpu, value),
        }
        M::returned(&mut task.placed.cpu);
        Self::resume(memories, task)
    }

    /// 関数から戻る呼び出し。
    ///
    /// # 契約
    /// - 後: 枠の状態から続く。戻れなければ SIGSEGV を配る @test(handlers_run_like_linux)
    fn returns(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, form: Return) -> Result<Step, End> {
        let mut memory = memories.of(task.placed.process)?;
        M::returned(&mut task.placed.cpu);
        match M::resumed(&mut task.placed.cpu, &mut memory, form)? {
            Resumed::Whole(restored) => {
                task.signals.block(Change::Replace, restored.blocked);
                if let Some(stack) = restored.stack {
                    // (戻せない設定は、今のまま)
                    match task.signals.set_stack(stack, Standing { pointer: restored.pointer, smallest: smallest_stack(M::ABI) }) {
                        Ok(()) | Err(_) => {}
                    }
                }
                Self::resume(memories, task)
            }
            Resumed::Broken => {
                task.process.handlers.surrender(Signal::SEGMENTATION);
                Ok(Step::Over(End::Signaled(Signal::SEGMENTATION)))
            }
        }
    }

    /// `task` のシステムコール `request` を処理する。`resumed` は、待っていた呼び出しを続けるときの、待った理由。
    ///
    /// # 契約
    /// - 拒む: 扱わない使い方、ホストか kome の失敗なら `End`
    /// - 後: 呼び出しの結果に従う、次の一歩 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, task, host, input, disk — 途中まで処理して止まる (実行は終わる)
    fn call<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, host: &mut H, input: &mut I, disk: &mut Disk<S>, (options, request, resumed): (Options, Request, Option<Waits>)) -> Result<Step, End> {
        if let Some(form) = M::returning(request.number) {
            return Self::returns(memories, task, form);
        }
        // (呼んでいるプロセスは、表から外れている。残っているシグナルがあれば、ホストでは待たずに中断を調べる)
        // (タイマーが掛かっていれば、待つ呼び出しは SIGALRM で中断できるように外で待つ)
        let others = self.tasks.alive().is_some() || task.signals.any_pending(&task.process.handlers) || task.process.timer.deadline().is_some() || options.yields;
        // (呼び出しの中でホストの時刻を待つのは、他に進むプロセスの無いときだけ。その前までは、呼んだプロセスも動いていた)
        let (now, active) = (host.now().nanos(), self.active().saturating_add(1));
        self.load.advance(Passed { now, active });
        // (sendfile の写す元が OS の層の作るファイルなら、先に内容を作る)
        if let Some(source) = calls::sent_from(M::ABI, &request)
            && let Some((told @ (Told::Mounts(_) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::LocalSockets | Told::Fixed(_)), at)) = disk.files.told_read(source)
            && (at == 0 || disk.files.kept(source).is_none())
            && let Some(text) = self.text(memories, task, disk, told, clocks(host))?
        {
            disk.files.keep(source, text).map_err(broken)?;
        }
        let mut memory = memories.of(task.placed.process)?;
        let outcome = match M::own_call(&mut task.placed.cpu, &mut memory, &request) {
            Ok(None) => Service { abi: M::ABI, memory, host, input, disk, number: task.thread, thread: &mut task.own, process: &mut task.process, signals: &mut task.signals, resumed, space: task.placed.process, futexes: &mut self.futexes, others }.call(&request)?,
            Ok(Some(value)) => calls::Outcome::Answer(value),
            Err(failure) => calls::settle(request.number, Err(failure))?,
        };
        if !others {
            self.load.advance(Passed { now: host.now().nanos(), active: 0 });
        }
        let end = match outcome {
            calls::Outcome::Answer(value) => return Self::answer(memories, task, value),
            calls::Outcome::Exit(code) => End::Exited(code),
            calls::Outcome::Killed(signal) => End::Signaled(signal),
            calls::Outcome::Execute(loaded) => {
                self.replace(memories, task, input, *loaded, options)?;
                return Ok(Step::Again);
            }
            calls::Outcome::Spawn(spawn) => {
                let child = match self.spawn(memories, task, disk, spawn, host.now().nanos())? {
                    Ok(child) => child,
                    // (作れなければ、何も作らずに断る)
                    Err(refused) => {
                        let calls::Outcome::Answer(value) = calls::settle(request.number, Err(refused))? else { return Err(state("作れない理由が答えでない")) };
                        return Self::answer(memories, task, value);
                    }
                };
                M::answer(&mut task.placed.cpu, child.into());
                M::returned(&mut task.placed.cpu);
                return match spawn.kind {
                    Kind::Thread | Kind::Process { sharing: Sharing::Copy, .. } => Self::resume(memories, task),
                    Kind::Process { sharing: Sharing::CopyAndWait | Sharing::Borrow, .. } => Ok(Step::Suspend),
                };
            }
            calls::Outcome::Left(code) => return Ok(Step::Left(code)),
            calls::Outcome::Await(wanted) => {
                return match self.collect(memories, task, disk, wanted)? {
                    Some(value) => Self::answer(memories, task, value),
                    None => match task.signals.interrupting(&task.process.handlers) {
                        Some(restarts) => Self::interrupted(memories, task, restarts, Interruption::Restartable),
                        None => Ok(Step::Wait(wanted)),
                    },
                };
            }
            calls::Outcome::Refusing { errno, at } => {
                let value = if Self::informed(memories, task, at, None)? { failure(errno) } else { failure(Errno::BadAddress) };
                return Self::answer(memories, task, value);
            }
            calls::Outcome::Jobs(wanted) => match self.jobs(task, wanted) {
                Ok(value) => return Self::answer(memories, task, value),
                Err(case) => End::Unsupported(Unsupported::Use { call: request.number, case }),
            },
            calls::Outcome::Send(sending) => match self.send(task, sending) {
                Ok(value) => return Self::answer(memories, task, value),
                Err(case) => End::Unsupported(Unsupported::Use { call: request.number, case }),
            },
            calls::Outcome::Told(read) => {
                let clocks = clocks(host);
                let value = self.tell(memories, task, disk, read, clocks)?;
                return Self::answer(memories, task, value);
            }
            calls::Outcome::System(at) => {
                let value = self.system(memories, task, disk, host.now().nanos(), at)?;
                return Self::answer(memories, task, value);
            }
            calls::Outcome::Schedule(wanted) => match self.scheduler(memories, task, wanted)? {
                Ok(value) => return Self::answer(memories, task, value),
                Err(case) => End::Unsupported(Unsupported::Use { call: request.number, case }),
            },
            calls::Outcome::Block(waits) => {
                let Some(restarts) = task.signals.interrupting(&task.process.handlers) else { return Ok(Step::Block(Pending { request, waits })) };
                let memory = memories.of(task.placed.process)?;
                let otherwise = Service { abi: M::ABI, memory, host, input, disk, number: task.thread, thread: &mut task.own, process: &mut task.process, signals: &mut task.signals, resumed: Some(waits), space: task.placed.process, futexes: &mut self.futexes, others }.interrupted(&request)?;
                return Self::interrupted(memories, task, restarts, otherwise);
            }
        };
        Ok(Step::Over(end))
    }

    /// `task` の順番と CPU の呼び出しを行い、戻す答えを返す。
    ///
    /// # 契約
    /// - 拒む: 実行の外のプロセス (番号 1 と始めの親) を指すものは扱わない使い方
    /// - 後: nice 値は写したプロセスと実行し直したプロセスに引き継ぎ、大きいほど順番が短い @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, task — 結果を一部書いた後で断る
    fn scheduler(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, wanted: SchedulerCall) -> Result<Result<u64, Case>, End> {
        let caller = task.process.holder(task.thread, &task.own);
        let outside = |process: u32| process == 1 || process == self.outer.process;
        Ok(Ok(match wanted {
            SchedulerCall::Priority { which, who } => match Which::numbered(priority::Named { which, who }, &caller) {
                Ok(Which::Process(process)) if outside(process) => return Ok(Err(Case::OtherProcess)),
                Ok(which) => match priority::strongest(&self.holders(task), which) {
                    Ok(value) => value,
                    Err(errno) => failure(errno),
                },
                Err(errno) => failure(errno),
            },
            SchedulerCall::SetPriority { which, who, value } => match Which::numbered(priority::Named { which, who }, &caller) {
                Ok(Which::Process(process)) if outside(process) => return Ok(Err(Case::OtherProcess)),
                Ok(which) => {
                    let niceness = Niceness::clamped(value);
                    let (changed, answer) = priority::change(&self.holders(task), caller.user, which, niceness);
                    for process in changed {
                        self.renice(task, process, niceness);
                    }
                    match answer {
                        Ok(()) => 0,
                        Err(errno) => failure(errno),
                    }
                }
                Err(errno) => failure(errno),
            },
            // (持ち分を使い切ったことにして、待っている相手に順番を譲る)
            SchedulerCall::Yield => {
                self.used = u64::MAX;
                0
            }
            SchedulerCall::Affinity { process, length, at } => {
                let wide = match M::ABI {
                    Abi::I386 => false,
                    Abi::Arm64 => true,
                };
                match affinity::told(length, wide) {
                    Ok(mask) => {
                        if outside(process) {
                            return Ok(Err(Case::OtherProcess));
                        }
                        if process != 0 && self.holders(task).iter().all(|holder| holder.process != process) {
                            failure(Errno::NoProcess)
                        } else {
                            let mut memory = memories.of(task.placed.process)?;
                            if M::ABI.reaches(at, len64(mask.len())) && memory.copy_out(at, mask)? == mask.len() { len64(mask.len()) } else { failure(Errno::BadAddress) }
                        }
                    }
                    Err(errno) => failure(errno),
                }
            }
            SchedulerCall::SetAffinity { process, length, at } => {
                // (CPU の集まりは 8 バイトまでを読む)
                let mut mask = [0; 8];
                let length = match usize::try_from(length) {
                    Ok(length) => length.min(mask.len()),
                    // (番地の幅に収まらない長さは、CPU の集まりより長い)
                    Err(std::num::TryFromIntError { .. }) => mask.len(),
                };
                let read = mask.get_mut(..length).ok_or(state("CPU の集まりの長さ"))?;
                let mut memory = memories.of(task.placed.process)?;
                if !M::ABI.reaches(at, len64(length)) || memory.copy_in(at, read)? != length {
                    return Ok(Ok(failure(Errno::BadAddress)));
                }
                if outside(process) {
                    return Ok(Err(Case::OtherProcess));
                }
                let holders = self.holders(task);
                let target = holders.iter().find(|holder| holder.process == if process == 0 { caller.process } else { process });
                match target {
                    None => failure(Errno::NoProcess),
                    Some(holder) if caller.user != 0 && caller.user != holder.user => failure(Errno::NotPermitted),
                    Some(_) => match affinity::accepted(&mask) {
                        Ok(()) => 0,
                        Err(errno) => failure(errno),
                    },
                }
            }
        }))
    }

    /// 全てのプロセスの、nice 値の判断に要るもの。終わって受け取られていないものも入る。`task` は表から外れている呼んだプロセス。
    fn holders(&self, task: &Task<M::Cpu>) -> Vec<Holder> {
        let pid = task.process.number();
        let mut holders = vec![task.process.holder(task.thread, &task.own)];
        for thread in self.tasks.siblings(pid) {
            if let Some(entry) = self.tasks.sibling(pid, thread) {
                holders.push(task.process.holder(thread, &entry.strand.own));
            }
        }
        self.tasks.hold(&mut holders);
        holders
    }

    /// 番号 `thread` のスレッドの nice 値を `niceness` にする。
    fn renice(&mut self, task: &mut Task<M::Cpu>, thread: u32, niceness: Niceness) {
        if thread == task.thread {
            task.own.niceness = niceness;
            return;
        }
        self.tasks.renice(thread, niceness);
    }

    /// 呼んだプロセスを除く、動けるプロセスの数 (割り込めずに待つものも数える)。
    fn active(&self) -> u64 {
        self.tasks.count(|run, halted| matches!(run, Run::Ready | Run::Suspended) && !halted)
    }

    /// `task` の呼んだ sysinfo の様子を `at` に書き、戻す答えを返す。主記憶は一つの対応づけの上限と同じ量で、置いている内容と
    /// 根の木 (tmpfs) の使う量の残りが空いている。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: 起動からの時間・負荷・主記憶・プロセスの数 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, task — 前の部分を書いた後で断る
    fn system<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &mut Disk<S>, uptime: u64, at: u64) -> Result<u64, End> {
        let usage = self.usage(memories, task, disk)?;
        let system = System {
            uptime,
            loads: self.load.levels(),
            total: usage.total,
            free: usage.free,
            shared: usage.shared,
            processes: len64(self.tasks.len()).saturating_add(1),
        };
        let words = match M::ABI {
            Abi::I386 => Words::Narrow,
            Abi::Arm64 => Words::Long,
        };
        let bytes = system.record(words);
        let mut memory = memories.of(task.placed.process)?;
        Ok(if M::ABI.reaches(at, len64(bytes.len())) && memory.copy_out(at, &bytes)? == bytes.len() { 0 } else { failure(Errno::BadAddress) })
    }

    /// 主記憶の使い方。主記憶は一つの対応づけの上限と同じ量で、置いている内容と根の木 (tmpfs) の使う量の残りが空いている。
    fn usage<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &mut Disk<S>) -> Result<Usage, End> {
        let root = disk.files.volume(sake_files::Path::here(b"/")).map_err(broken)?;
        let files = root.blocks.saturating_sub(root.free).saturating_mul(PAGE_BYTES);
        // (写したプロセスと分け合う所は番号ごとに、vfork で借りたメモリは空間ごとに、一度数える)
        let mut mappings = BTreeMap::new();
        let (mut counted, mut committed) = (Vec::new(), 0_u64);
        let mut placed = self.tasks.placed();
        placed.push(task.placed.process);
        for space in placed {
            if counted.contains(&space) {
                continue;
            }
            counted.push(space);
            let memory = memories.of(space)?;
            committed = committed.saturating_add(memory.committed());
            for (number, size, bytes) in memory.shared_resident()? {
                let held = mappings.entry(number).or_insert((0_u64, 0_u64));
                *held = (held.0.max(size), held.1.max(bytes));
            }
        }
        let (mut size, mut mapped) = (0_u64, 0_u64);
        for (each, bytes) in mappings.values() {
            size = size.saturating_add(*each);
            mapped = mapped.saturating_add(*bytes);
        }
        let held = memories.spaces.held_bytes();
        Ok(Usage {
            total: MACHINE_MEMORY,
            free: MACHINE_MEMORY.saturating_sub(held).saturating_sub(files),
            shared: files.saturating_add(mapped),
            private: held.saturating_sub(mapped),
            mapped,
            committed: committed.saturating_add(size),
        })
    }

    /// グループの判断に要る、全てのプロセス。`task` は表から外れている呼んだプロセス。
    fn members(&self, task: &Task<M::Cpu>) -> Vec<Member> {
        let mut members = Vec::new();
        self.tasks.all_members(&mut members);
        members.extend([task.process.member(), self.outer]);
        members
    }

    /// プロセスグループとセッションの呼び出しを処理し、戻す答えを返す。
    ///
    /// # 契約
    /// - 拒む: 番号 1 のプロセスを指す呼び出しは扱わない使い方
    /// - 後: [`groups`] の判断の通り @test(groups_behave_like_linux)
    fn jobs(&mut self, task: &mut Task<M::Cpu>, wanted: JobCall) -> Result<u64, Case> {
        let members = self.members(task);
        let caller = task.process.number();
        let found = |process: u32| {
            if process == 1 {
                return Err(Case::OtherProcess);
            }
            let process = if process == 0 { caller } else { process };
            Ok(members.iter().find(|member| member.process == process))
        };
        let absent = failure(Errno::NoProcess);
        Ok(match wanted {
            JobCall::Group(process) => found(process)?.map(|member| member.group.into()).absent(Absent::NotFound, absent),
            JobCall::Session(process) => found(process)?.map(|member| member.session.into()).absent(Absent::NotFound, absent),
            JobCall::Join { process, group } => {
                found(process)?;
                match groups::join(&members, groups::Joining { caller, process, group }) {
                    Ok((moved, group)) => {
                        if moved == caller {
                            task.process.join(group);
                        } else {
                            let Some(moving) = self.tasks.get_mut(moved).and_then(Slot::state_mut) else { return Ok(absent) };
                            moving.join(group);
                        }
                        0
                    }
                    Err(errno) => failure(errno),
                }
            }
            JobCall::Lead => match groups::lead(&members, caller) {
                Ok(session) => {
                    task.process.lead(session);
                    session.into()
                }
                Err(errno) => failure(errno),
            },
        })
    }

    /// `task` の頼んだシグナルを送り、戻す答えを返す。
    ///
    /// # 契約
    /// - 拒む: 実行の外のプロセス (番号 1 と始めの親) を指すもの、止める既定の動作、子を待って止まっている親を終わらせるシグナルは扱わない使い方
    /// - 後: 相手が居なければ ESRCH、次に知らないシグナルは EINVAL。終わって受け取られていないプロセスへは何もせずに 0。スレッドを指す実時間シグナルが一杯なら EAGAIN。他は相手に残して 0。グループへは中の全員へ (実行の外のプロセスには届かない) @test(signals_are_sent_like_linux) @test(groups_behave_like_linux)
    fn send(&mut self, task: &mut Task<M::Cpu>, sending: Sending) -> Result<u64, Case> {
        let sender = task.process.identity(&task.own);
        let Sending { target, group, signal, directed } = sending;
        let recipient = if directed { Recipient::Process(target) } else { Recipient::numbered(target) };
        let recipients = match recipient {
            Recipient::Process(number) => {
                // (番号 1 は root のものなので、他の利用者は、番号を確かめた後で断られる)
                if number == 1 && sender.user != 0 {
                    // (番号 1 のプロセスのスレッドは、番号 1 の一つだけ)
                    if group.is_some_and(|group| group != target) {
                        return Ok(failure(Errno::NoProcess));
                    }
                    let known = signal == 0 || Signal::numbered(signal).is_some();
                    return Ok(failure(if known { Errno::NotPermitted } else { Errno::Invalid }));
                }
                if number == 1 || number == self.outer.process {
                    return Err(Case::OtherProcess);
                }
                // (スレッドの番号は、そのプロセスを指す)
                match self.owner(task, number) {
                    Some(process) => vec![process],
                    None => Vec::new(),
                }
            }
            Recipient::OwnGroup | Recipient::Group(_) | Recipient::Everyone => groups::recipients(&self.members(task), sender.process, recipient),
        };
        if recipients.is_empty() || group.is_some_and(|group| recipients.first() != Some(&group)) {
            return Ok(failure(Errno::NoProcess));
        }
        if signal == 0 {
            return Ok(0);
        }
        let Some(signal) = Signal::numbered(signal) else { return Ok(failure(Errno::Invalid)) };
        let cause = if directed { Cause::Directed { process: sender.process, user: sender.user } } else { Cause::Sent { process: sender.process, user: sender.user } };
        let queue = if directed { Queue::Thread } else { Queue::Process };
        let mut answer = 0;
        let mut continued = Vec::new();
        for recipient in recipients {
            let own = recipient == sender.process;
            let thread = if directed {
                target
            } else if own {
                task.thread
            } else {
                // (終わって受け取られていないプロセスには、何も残さない)
                let Some(leader) = self.tasks.leader(recipient) else { continue };
                leader
            };
            if thread == task.thread {
                answer = schedule::post(&mut task.process.handlers, &mut task.signals, false, signal, cause, queue).map_err(unsendable)?;
                continue;
            }
            // (先に終わった長のスレッドにも、何も残さない)
            let found = if own {
                self.tasks.sibling_mut(recipient, thread).map(|entry| (&mut task.process, entry))
            } else {
                self.tasks.thread_mut(thread).map(|table::Held { state, entry }| (state, entry))
            };
            let Some((held, entry)) = found else { continue };
            let suspended = entry.run == Run::Suspended;
            answer = schedule::post(&mut held.handlers, &mut entry.strand.signals, suspended, signal, cause, queue).map_err(unsendable)?;
            // (続けるシグナルと SIGKILL は、止めていても無視していても、止まったプロセスを進める)
            if signal == Signal::CONTINUE || signal == Signal::KILL {
                let resumed = held.job.resume();
                if resumed && signal == Signal::CONTINUE {
                    continued.push(recipient);
                }
            }
        }
        for process in continued {
            self.tell_parent(Some(task), process, jobcontrol::Change::Continued);
        }
        Ok(answer)
    }

    /// `task` の読む `/proc/<番号>` のファイルの内容を写して、戻す答えを返す。引数の並びは読むたびに今のメモリから作り、様子の一行は
    /// 先頭から読むときに作って、続きはその写しを読む。
    ///
    /// # 契約
    /// - 拒む: 持ち主がもう居なければ ESRCH、書く先に触れられなければ EFAULT
    /// - 後: 写した長さ。終わって受け取られていないプロセスの引数の並びは 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, disk, task — 写した後で止まる
    fn tell<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &mut Disk<S>, read: ToldRead, clocks: Clocks) -> Result<u64, End> {
        let ToldRead { fd, told, from, at, count } = read;
        if !M::ABI.reaches(at, count) {
            return Ok(failure(Errno::BadAddress));
        }
        let asked = cmdline::Part { at: from, count };
        let piece = match told {
            Told::Arguments(process) => {
                let Some((area, arguments)) = self.arguments(memories, task, process.0)? else { return Ok(failure(Errno::NoProcess)) };
                cmdline::piece(&area, arguments, asked).to_vec()
            }
            Told::Environment(process) => {
                let Some((area, arguments)) = self.arguments(memories, task, process.0)? else { return Ok(failure(Errno::NoProcess)) };
                cmdline::environment(&area, arguments, asked).to_vec()
            }
            Told::Name(_) | Told::Status(_) | Told::Report(_) | Told::Mounts(_) | Told::Maps(_) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::LocalSockets | Told::Fixed(_) => {
                if from == 0 || disk.files.kept(fd).is_none() {
                    let Some(line) = self.text(memories, task, disk, told, clocks)? else { return Ok(failure(Errno::NoProcess)) };
                    disk.files.keep(fd, line).map_err(broken)?;
                }
                let Some(text) = disk.files.kept(fd) else { return Err(state("写したはずの内容が無い")) };
                cmdline::part(text, asked).to_vec()
            }
        };
        let written = memories.of(task.placed.process)?.copy_out(at, &piece)?;
        if written == 0 && !piece.is_empty() {
            return Ok(failure(Errno::BadAddress));
        }
        let written = len64(written);
        disk.files.told_passed(fd, written).map_err(broken)?;
        Ok(written)
    }

    /// 読むときに内容の全体を作るファイルの内容。居ないプロセスのものは `None`。
    fn text<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &mut Disk<S>, told: Told, clocks: Clocks) -> Result<Option<Vec<u8>>, End> {
        Ok(match told {
            Told::Arguments(_) | Told::Environment(_) => return Err(state("引数と環境の並びは全体を作らない")),
            Told::Name(process) => self.name(task, process.0),
            Told::Status(process) => self.line(memories, task, process.0)?,
            Told::Report(process) => self.report_on(memories, task, disk, process.0)?,
            Told::Maps(process) => self.maps(memories, task, disk, process.0)?,
            Told::Mounts(_) => {
                let root = disk.files.volume(sake_files::Path::here(b"/")).map_err(broken)?;
                Some(volume::mounts(volume::Room { blocks: root.blocks, files: root.files }))
            }
            Told::Processors => Some(cpuinfo::cpuinfo(&self.machine.processor())),
            Told::Memory => Some(self.usage(memories, task, disk)?.meminfo()),
            Told::Uptime => Some(system::uptime(system::Ran { uptime: clocks.uptime, busy: self.busy })),
            Told::Statistics => {
                let waiting = self.tasks.count(|run, _| run == Run::Suspended);
                let counted = Counted {
                    uptime: clocks.uptime,
                    busy: self.busy,
                    niced: self.niced,
                    booted: clocks.booted,
                    switches: self.switches,
                    started: self.spawned,
                    running: self.active().saturating_add(1).saturating_sub(waiting),
                    blocked: waiting,
                };
                Some(system::statistics(&counted))
            }
            Told::LocalSockets => {
                let open = disk.files.sockets();
                let mut sockets = Vec::with_capacity(open.len());
                for row in &open {
                    let link = match row.link {
                        SocketLink::Alone => net::Link::Alone,
                        SocketLink::Joined => net::Link::Joined,
                        SocketLink::Cut => net::Link::Cut,
                        SocketLink::Message { referrers, established } => net::Link::Message { referrers, established },
                    };
                    sockets.push(net::Row { kind: calls::socket_kind(row.kind), inode: row.inode, link, listening: row.listening, name: &row.name });
                }
                Some(net::local(&sockets))
            }
            Told::Fixed(Fixed::Tcp) => Some(net::tcp(&disk.files.internet_rows(Transport::Stream))),
            Told::Fixed(Fixed::Udp) => Some(net::udp(&disk.files.internet_rows(Transport::Datagram))),
            Told::Fixed(Fixed::Raw) => Some(net::RAW.to_vec()),
            // (ブロック装置が一つも無ければ、本物の Linux は `partitions` の見出しも書かない)
            Told::Fixed(Fixed::Modules | Fixed::Partitions) => Some(Vec::new()),
            Told::Fixed(Fixed::Version) => Some(system::version(calls::RELEASE, calls::BUILD)),
            Told::Fixed(Fixed::Filesystems) => Some(volume::filesystems()),
            Told::Fixed(Fixed::Tainted) => Some(b"0\n".to_vec()),
            Told::Fixed(Fixed::LogRestriction) => Some(b"1\n".to_vec()),
            Told::Fixed(Fixed::NodeName) => Some(system::setting(calls::NODE_NAME)),
            Told::Fixed(Fixed::DomainName) => Some(system::setting(calls::DOMAIN_NAME)),
            Told::Fixed(Fixed::SystemName) => Some(system::setting(calls::SYSTEM_NAME)),
            Told::Fixed(Fixed::Release) => Some(system::setting(calls::RELEASE)),
            Told::Fixed(Fixed::Build) => Some(system::setting(calls::BUILD)),
            Told::Fixed(Fixed::GroupLimit) => Some(format!("{}\n", system::SUPPLEMENTARY_GROUPS_MAX).into_bytes()),
            Told::Fixed(Fixed::Routes) => Some(net::ROUTES.to_vec()),
            Told::Fixed(Fixed::Devices) => Some(net::devices(netlink::interfaces(disk.files.network_source()).iter().map(|interface| interface.name))),
            Told::Load => {
                let total = len64(self.tasks.len()).saturating_add(1);
                Some(system::loadavg(self.load.levels(), system::Tasks { runnable: self.active().saturating_add(1), total, last: self.next.saturating_sub(1) }))
            }
        })
    }

    /// プロセス `process` の引数の文字列のあった所 ([`ProcessMemory::argument_strings`])。居なければ `None`。
    fn arguments(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, process: u32) -> Result<Option<(Vec<u8>, usize)>, End> {
        // (呼んだプロセスは、表から外れている)
        if process == task.process.number() {
            return Self::argument_strings(memories, &task.placed).map(Some);
        }
        match self.tasks.get(process) {
            None => Ok(None),
            // (終わって受け取られていないプロセスには、引数の並びが無い)
            Some(Slot::Zombie(_)) => Ok(Some((Vec::new(), 0))),
            Some(Slot::Live(_) | Slot::Lent(_)) => {
                let leader = self.tasks.leader(process).ok_or(state("スレッドの無いプロセス"))?;
                let (_, entry) = self.tasks.thread(leader).ok_or(state("スレッドの無いプロセス"))?;
                Self::argument_strings(memories, &entry.strand.placed).map(Some)
            }
        }
    }

    /// 呼んだプロセスの長のスレッドの様子。長が先に終わっていれば `None`。
    fn leading<'a>(&'a self, task: &'a Task<M::Cpu>) -> Option<(View<'a, M::Cpu>, Activity)> {
        let pid = task.process.number();
        let threads = self.tasks.population(pid).saturating_add(1);
        if task.thread == pid {
            return Some((task.view(threads), Activity::Running));
        }
        let entry = self.tasks.sibling(pid, pid)?;
        Some((entry.view(&task.process, threads), entry.activity()))
    }

    /// プロセス `process` の `/proc/<番号>/maps` の内容。居なければ `None`。
    fn maps<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, process: u32) -> Result<Option<Vec<u8>>, End> {
        let space = if process == task.process.number() {
            task.placed.process
        } else {
            match self.tasks.get(process) {
                None => return Ok(None),
                // (終わって受け取られていないプロセスには、対応が無い)
                Some(Slot::Zombie(_)) => return Ok(Some(Vec::new())),
                Some(Slot::Live(_) | Slot::Lent(_)) => {
                    let leader = self.tasks.leader(process).ok_or(state("スレッドの無いプロセス"))?;
                    let (_, entry) = self.tasks.thread(leader).ok_or(state("スレッドの無いプロセス"))?;
                    entry.strand.placed.process
                }
            }
        };
        let layout = memories.layouts.get(&space).ok_or(state("番地の使い方の無いプロセス"))?;
        layout.listed(|file| disk.files.mapped(file).map_err(broken)).map(Some)
    }

    /// プロセス `process` の `/proc/<番号>/comm` の内容。居なければ `None`。
    fn name(&self, task: &Task<M::Cpu>, process: u32) -> Option<Vec<u8>> {
        let name = if process == task.process.number() {
            match (self.leading(task), task.process.departed) {
                (Some((view, _)), _) => view.own.name(),
                (None, Some(departed)) => departed.name(),
                (None, None) => task.own.name(),
            }
        } else {
            match self.tasks.get(process)? {
                Slot::Zombie(zombie) => zombie.own.name(),
                Slot::Live(table::Process { state: ProcessState { departed: Some(departed), .. }, .. }) => departed.name(),
                Slot::Live(_) | Slot::Lent(_) => self.tasks.thread(self.tasks.leader(process)?)?.1.strand.own.name(),
            }
        };
        let mut text = name.split(|byte| *byte == 0).next().absent_default(Absent::Empty).to_vec();
        text.push(b'\n');
        Some(text)
    }

    /// プロセス `process` の `/proc/<番号>/stat` の一行。居なければ `None`。
    fn line(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, process: u32) -> Result<Option<Vec<u8>>, End> {
        // (先に終わった長の終了コードは、プロセスが終わるまで親に伝わらない)
        let ended = |departed: Thread, held: &ProcessState, threads: u64| report(&departed, held, &Signals::default(), Life::Ended(Exit::Code(0)), threads);
        if process == task.process.number() {
            return match self.leading(task) {
                Some((view, activity)) => Self::living(memories, &view, activity).map(Some),
                None => Ok(task.process.departed.map(|departed| ended(departed, &task.process, self.tasks.population(process).saturating_add(2)))),
            };
        }
        match self.tasks.get(process) {
            None => Ok(None),
            Some(Slot::Zombie(zombie)) => Ok(Some(report(&zombie.own, &zombie.process, &zombie.signals, Life::Ended(exit(&zombie.end)?), 1))),
            Some(Slot::Live(table::Process { state: held @ ProcessState { departed: Some(departed), .. }, .. })) => Ok(Some(ended(*departed, held, self.tasks.population(process)))),
            Some(Slot::Live(_) | Slot::Lent(_)) => {
                let leader = self.tasks.leader(process).ok_or(state("スレッドの無いプロセス"))?;
                let (state, entry) = self.tasks.thread(leader).ok_or(crate::end::state("スレッドの無いプロセス"))?;
                Self::living(memories, &entry.view(state, self.tasks.population(process)), entry.activity()).map(Some)
            }
        }
    }

    /// 番号 `process` の `status` の内容。居なければ `None`。
    fn report_on<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, process: u32) -> Result<Option<Vec<u8>>, End> {
        // (残っているシグナルの数は、利用者ごとに数える)
        let user = task.own.user();
        let mut queued = len64(task.signals.queued(&task.process.handlers));
        queued = queued.saturating_add(self.tasks.queued_by(user));
        let ended = |departed: Thread, held: &ProcessState, threads: u64| describe(&departed, held, &Signals::default(), status::Life::Ended, (queued, threads));
        if process == task.process.number() {
            return match self.leading(task) {
                Some((view, activity)) => Self::reported(memories, &view, disk, told_activity(activity), queued).map(Some),
                None => Ok(task.process.departed.map(|departed| ended(departed, &task.process, self.tasks.population(process).saturating_add(2)))),
            };
        }
        match self.tasks.get(process) {
            None => Ok(None),
            Some(Slot::Zombie(zombie)) => Ok(Some(describe(&zombie.own, &zombie.process, &zombie.signals, status::Life::Ended, (queued, 1)))),
            Some(Slot::Live(table::Process { state: held @ ProcessState { departed: Some(departed), .. }, .. })) => Ok(Some(ended(*departed, held, self.tasks.population(process)))),
            Some(Slot::Live(_) | Slot::Lent(_)) => {
                let leader = self.tasks.leader(process).ok_or(state("スレッドの無いプロセス"))?;
                let (held, entry) = self.tasks.thread(leader).ok_or(state("スレッドの無いプロセス"))?;
                Self::reported(memories, &entry.view(held, self.tasks.population(process)), disk, told_activity(entry.activity()), queued).map(Some)
            }
        }
    }

    /// 終わっていないプロセス `task` の `status` の内容。
    fn reported<S: Store>(memories: &mut Memories<'_, M::Region>, task: &View<'_, M::Cpu>, disk: &Disk<S>, activity: status::Activity, queued: u64) -> Result<Vec<u8>, End> {
        let process = task.process.number();
        let Some((umask, descriptors)) = disk.files.holdings(sake_files::Process(process)) else { return Err(state("生きているプロセスの記述子の表が無い")) };
        let (sizes, text) = memories.of(task.placed.process)?.sizes()?;
        let activity = if task.process.job.halted().is_some() { status::Activity::Stopped } else { activity };
        let life = status::Life::Alive { activity, umask, descriptors, sizes, text };
        Ok(describe(task.own, task.process, task.signals, life, (queued, task.threads)))
    }

    /// 終わっていないプロセス `task` の一行。
    fn living(memories: &mut Memories<'_, M::Region>, task: &View<'_, M::Cpu>, activity: Activity) -> Result<Vec<u8>, End> {
        let memory = memories.of(task.placed.process)?.measures()?;
        let activity = if task.process.job.halted().is_some() { Activity::Stopped } else { activity };
        Ok(report(task.own, task.process, task.signals, Life::Alive(activity, memory), task.threads))
    }

    /// `placed` の引数の文字列のあった所 ([`ProcessMemory::argument_strings`])。
    fn argument_strings(memories: &mut Memories<'_, M::Region>, placed: &Placed<M::Cpu>) -> Result<(Vec<u8>, usize), End> {
        memories.of(placed.process)?.argument_strings()
    }

    /// システムコールの答えを戻して、実行待ちにする。
    fn answer(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, value: u64) -> Result<Step, End> {
        M::answer(&mut task.placed.cpu, value);
        M::returned(&mut task.placed.cpu);
        Self::resume(memories, task)
    }

    /// 処理を終えたスレッドを実行待ちへ戻す。
    fn resume(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>) -> Result<Step, End> {
        memories.spaces.of(task.placed.process).resume(task.placed.thread)?;
        Ok(Step::Again)
    }

    /// `parent` から `spawn` の頼むプロセスかスレッドを作り、その番号を返す。
    ///
    /// # 契約
    /// - 拒む: 子の局所の場所を置けなければ、何も作らずに `Failure`。資源の上限と kome の失敗なら `End`
    /// - 後: 子のプロセスは親のメモリ (写すなら、分け合う所の他は写し)・記述子・シグナルの設定で、スレッドは親のプロセスのまま、0 の答えから続ける @test(processes_behave_like_linux) @test(threads_behave_like_linux)
    /// - 失敗: 変えうる self, disk, parent — 途中まで作って止まる (実行は終わる)
    fn spawn<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, parent: &Task<M::Cpu>, disk: &mut Disk<S>, spawn: Spawn, now: u64) -> Result<Result<u32, crate::mman::Failure>, End> {
        let mut cpu = parent.placed.cpu.clone();
        M::answer(&mut cpu, 0);
        M::returned(&mut cpu);
        if spawn.stack != 0 {
            M::set_pointer(&mut cpu, spawn.stack)?;
        }
        if let Some(value) = spawn.thread_local {
            let mut memory = memories.of(parent.placed.process)?;
            if let Err(refused) = M::set_thread_local(&mut cpu, &mut memory, value) {
                return Ok(Err(refused));
            }
        }
        let mut pid = self.next;
        while self.tasks.contains_key(pid) || self.tasks.process_of(pid).is_some() || pid == parent.thread {
            pid = pid.checked_add(1).ok_or(state("プロセスの番号が尽きた"))?;
        }
        self.next = pid.checked_add(1).ok_or(state("プロセスの番号が尽きた"))?;
        self.spawned = self.spawned.saturating_add(1);
        let number = pid.to_le_bytes();
        let waiter = parent.thread;
        let mut memory = memories.of(parent.placed.process)?;
        // (番号を書けない番地でも、Linux は子を作る)
        if let Some(at) = spawn.parent_id_at {
            memory.copy_out(at, &number)?;
        }
        let (process, lease) = match spawn.kind {
            Kind::Thread | Kind::Process { sharing: Sharing::Borrow, .. } => {
                let lease = if spawn.kind == Kind::Thread { Lease::Own } else { Lease::Waited { parent: waiter } };
                (parent.placed.process, lease)
            }
            Kind::Process { sharing: sharing @ (Sharing::Copy | Sharing::CopyAndWait), .. } => {
                memory.fill_shared()?;
                let layout = memory.layout.clone();
                let process = memories.spaces.fork(parent.placed.process, M::ABI.width(), |at| layout.is_shared(at))?;
                memories.layouts.insert(process, layout.copied(self.serial()?));
                let lease = if sharing == Sharing::Copy { Lease::Own } else { Lease::Waited { parent: waiter } };
                (process, lease)
            }
        };
        let thread = memories.spaces.of(process).thread()?;
        let placed = Placed { cpu, process, thread };
        let mut own = parent.own.forked(spawn.cleared_at);
        if let Some(at) = spawn.child_id_at {
            memories.of(process)?.copy_out(at, &number)?;
        }
        match spawn.kind {
            Kind::Thread => {
                // (同じメモリのスレッドには、届けたやり直せる区間は引き継がれない)
                own.unregister();
                let child = Strand { placed, own, signals: parent.signals.spawned(), lease };
                self.tasks.join(parent.process.number(), pid, child);
            }
            Kind::Process { sharing, resets_handlers } => {
                if sharing == Sharing::Borrow {
                    own.unregister();
                }
                let mut state = parent.process.forked(pid);
                state.started = now;
                if resets_handlers {
                    state.handlers.reset();
                }
                let child = Strand { placed, own, signals: parent.signals.forked(), lease };
                disk.fork(sake_files::Process(pid)).map_err(broken)?;
                self.tasks.insert(pid, Slot::Live(table::Process { state, threads: BTreeMap::from([(pid, table::Entry { strand: child, run: Run::Ready })]) }));
            }
        }
        Ok(Ok(pid))
    }

    /// 番号 `number` の指すプロセス。`task` は表から外れている呼んだスレッド。
    fn owner(&self, task: &Task<M::Cpu>, number: u32) -> Option<u32> {
        let own = task.process.number();
        if number == task.thread || self.tasks.sibling(own, number).is_some() {
            Some(own)
        } else if self.tasks.contains_key(number) {
            Some(number)
        } else {
            self.tasks.process_of(number)
        }
    }

    /// スレッドの使っていたメモリを手放す。待っている親があれば、進められるようにする。`leaving` のスレッドは表に無い。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 他に使うスレッドが無ければメモリは無くなる。あれば、覚えた番地に 0 を書いて待ち手を一つ起こし、区画の変化とともに残る @test(processes_behave_like_linux) @test(threads_behave_like_linux)
    /// - 失敗: 変えうる self, leaving — 途中まで放して止まる (実行は終わる)
    fn release(&mut self, memories: &mut Memories<'_, M::Region>, leaving: Leaving<'_>) -> Result<(), End> {
        let Leaving { thread, space, running, own, lease, account } = leaving;
        let resident = memories.spaces.of(space).resident()?;
        account.own.peak = account.own.peak.max(resident);
        // (持ったままの robust futex は、メモリを手放す前に、持ち主が終わったと印す)
        let head = own.unguard();
        if head != 0 {
            let mut list = Robust::<M> { memory: memories.of(space)?, space, futexes: &mut self.futexes, failed: None };
            robust::release(&mut list, M::ABI.longs(), head, robust::Owner(thread));
            if let Some(end) = list.failed {
                return Err(end);
            }
        }
        let cleared_at = own.release();
        if self.tasks.placed().contains(&space) {
            let mut memory = memories.of(space)?;
            // (書けない番地でも、Linux は手放す)
            if cleared_at != 0 && memory.copy_out(cleared_at, &0_u32.to_le_bytes())? == 4 {
                let key = calls::shared_key(&memory, space, cleared_at);
                wake_one(&mut self.futexes, key);
            }
            memory.space.end_thread(running)?;
        } else {
            memories.finish(space)?;
        }
        self.futexes.waiters.leave(thread);
        // (待っていた親は、終わっていることもある)
        if let Lease::Waited { parent } = std::mem::replace(lease, Lease::Own)
            && let Some((waiting, run)) = self.tasks.take(parent)
        {
            if run == Run::Suspended {
                Self::resume(memories, &waiting)?;
                self.tasks.put(waiting, Run::Ready);
            } else {
                self.tasks.put(waiting, run);
            }
        }
        Ok(())
    }

    /// 呼んだスレッド `task` のメモリを手放してから、同じプロセスの他のスレッドを終わらせる。長のスレッドが残りに居れば、その持っていたものを返す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: プロセスのスレッドは表に無く、その使っていたメモリも無い @test(threads_behave_like_linux)
    /// - 失敗: 変えうる self, task — 途中まで放して止まる (実行は終わる)
    fn dismiss(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>) -> Result<Option<Thread>, End> {
        let pid = task.process.number();
        // (呼んだスレッドを先に手放すので、残りのスレッドが使うメモリは、最後の一つが手放すまで残る)
        self.release(memories, task.leaving())?;
        let mut leader = None;
        for thread in self.tasks.siblings(pid) {
            let Some(mut entry) = self.tasks.remove_sibling(pid, thread) else { continue };
            if thread == pid {
                leader = Some(entry.strand.own);
            }
            self.release(memories, entry.strand.leaving(thread, &mut task.process.account))?;
        }
        Ok(leader)
    }

    /// 呼んだスレッド `task` が終了コード `code` で終わる。残りのスレッドが無ければ、プロセスが終わる。
    ///
    /// # 契約
    /// - 後: 残りがあれば、呼んだスレッドだけが無くなる。無ければ、長が先に終わっていても `code` でプロセスが終わる @test(threads_behave_like_linux)
    /// - 失敗: 変えうる self, disk — 途中まで放して止まる (実行は終わる)
    fn left<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, disk: &mut Disk<S>, mut task: Task<M::Cpu>, code: u8) -> Result<(), End> {
        let pid = task.process.number();
        if self.tasks.siblings(pid).is_empty() {
            return self.over(memories, disk, pid, task, End::Exited(code));
        }
        if task.thread == pid {
            task.process.departed = Some(task.own);
        }
        self.release(memories, task.leaving())?;
        self.tasks.rejoin(task.process);
        Ok(())
    }

    /// 番号 `pid` (グループ `own_group`) のプロセスの、`wanted` への今の答え。
    fn reap(&self, pid: u32, own_group: u32, wanted: Await) -> Reap {
        schedule::reap(self.tasks.children(pid, own_group, wanted).into_iter(), wanted.at_once)
    }

    /// `wanted` の答えが決まれば、終わった子を一つ受け取って答える。まだ待つなら `None`。
    ///
    /// # 契約
    /// - 後: 終わった子があれば、番号の小さい子を除いて終わり方を書き、番号。当たる子が無ければ ECHILD、待たない頼みなら 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, disk, task — 子を除いた後で止まる
    fn collect<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, wanted: Await) -> Result<Option<u64>, End> {
        let Member { process: pid, group: own, .. } = task.process.member();
        let child = match self.reap(pid, own, wanted) {
            Reap::Take(child) => child,
            Reap::NoChild => return Self::unanswered(memories, task, wanted, failure(Errno::NoChild)).map(Some),
            Reap::Nothing => return Self::unanswered(memories, task, wanted, 0).map(Some),
            Reap::Wait => return Ok(None),
        };
        let kept = wanted.information.is_some_and(|information| information.kept);
        let (word, (code, status), user, usage) = match self.tasks.get(child) {
            Some(Slot::Zombie(zombie)) => {
                let waited = (exit(&zombie.end)?.word(), exit(&zombie.end)?.child(), zombie.process.identity(&zombie.own).user, zombie.process.account.whole());
                // (残す頼みなら、子はそのままで、使った量も足さない)
                if !kept {
                    self.tasks.remove(child);
                    task.process.account.children = task.process.account.children.joined(waited.3);
                    disk.files.forget(sake_files::Process(child)).map_err(broken)?;
                }
                waited
            }
            Some(Slot::Live(_) | Slot::Lent(_)) => {
                let waited = self.tasks.waited(child, wanted, kept).ok_or(state("知らせる変化が無い"))?;
                (waited.change.word(), waited.change.child(), waited.user, waited.usage)
            }
            None => return Err(state("知らせる子が無い")),
        };
        if wanted.status_at != 0 {
            let mut memory = memories.of(task.placed.process)?;
            if memory.copy_out(wanted.status_at, &word.to_le_bytes())? < 4 {
                return Ok(Some(failure(Errno::BadAddress)));
            }
        }
        if wanted.usage_at != 0 {
            let bytes = usage.rusage(M::ABI);
            let mut memory = memories.of(task.placed.process)?;
            if memory.copy_out(wanted.usage_at, &bytes)? < bytes.len() {
                return Ok(Some(failure(Errno::BadAddress)));
            }
        }
        let Some(information) = wanted.information else { return Ok(Some(child.into())) };
        let found = Found { code, process: child, user, status };
        Ok(Some(if Self::informed(memories, task, information.at, Some(found))? { 0 } else { failure(Errno::BadAddress) }))
    }

    /// 知らせる子の無い答え `value`。`waitid` は `siginfo` に 0 を書く。
    fn unanswered(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, wanted: Await, value: u64) -> Result<u64, End> {
        let written = match wanted.information {
            Some(information) => Self::informed(memories, task, information.at, None)?,
            None => true,
        };
        Ok(if written { value } else { failure(Errno::BadAddress) })
    }

    /// `waitid` の知らせを `at` に書く。`at` が 0 なら書かない。書けなければ偽。
    fn informed(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, at: u64, found: Option<Found>) -> Result<bool, End> {
        if at == 0 {
            return Ok(true);
        }
        if !M::ABI.reaches(at, SIGNAL_INFORMATION) {
            return Ok(false);
        }
        let mut memory = memories.of(task.placed.process)?;
        for (offset, value) in waiting::information(M::ABI.word() == 8, found) {
            if memory.copy_out(at.saturating_add(offset), &value.to_le_bytes())? < 4 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// 終わったプロセス `task` (番号 `pid`) の使っていたものを放し、子と親へ知らせる。
    ///
    /// # 契約
    /// - 後: 子は番号 1 の子になり、親に SIGCHLD を送る。親が待つなら終わり方が残る @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, disk — 途中まで放して止まる (実行は終わる)
    fn over<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, disk: &mut Disk<S>, pid: u32, mut task: Task<M::Cpu>, end: End) -> Result<(), End> {
        let leader = self.dismiss(memories, &mut task)?;
        // (先に終わったか、ここで終わらせた長のスレッドが、受け取られるまで残る)
        let own = match (leader, task.process.departed) {
            (Some(own), _) | (None, Some(own)) => own,
            (None, None) => task.own,
        };
        self.tasks.remove(pid);
        let attached = self.attached_groups(Some(task.process.member()));
        let alive = self.tasks.alive();
        if let Some(next) = alive {
            disk.files.exit(sake_files::Process(next)).map_err(broken)?;
        }
        self.orphan(disk, pid)?;
        self.hang_up(&attached);
        if pid == self.first {
            self.ended = Some(end);
            return Ok(());
        }
        let identity = task.process.identity(&own);
        let parent = identity.parent;
        let kept = match self.tasks.leader(parent) {
            Some(leader) => {
                let table::Held { state: held, entry: other } = self.tasks.thread_mut(leader).ok_or(state("スレッドの無いプロセス"))?;
                let (code, value) = exit(&end)?.child();
                let ticks = low32(task.process.account.own.ticks());
                // (SIGCHLD の既定は無視なので、送って終わることは無い)
                match other.strand.signals.send(&mut held.handlers, Signal::CHILD, Cause::Child { code, process: pid, user: identity.user, status: value, ticks }, Queue::Process) {
                    Sent::Ends | Sent::Passed | Sent::Full => {}
                }
                held.handlers.keeps_children()
            }
            // (終わって受け取られていない親には、知らせない)
            None => false,
        };
        if kept {
            self.tasks.insert(pid, Slot::Zombie(Zombie { own, process: task.process, signals: task.signals, end }));
        } else if alive.is_some() {
            disk.files.forget(sake_files::Process(pid)).map_err(broken)?;
        }
        Ok(())
    }

    /// プロセス `process` が止まるか続いたことを、親に SIGCHLD で知らせる。`caller` は表から外れている呼んだプロセス。
    fn tell_parent(&mut self, caller: Option<&mut Task<M::Cpu>>, process: u32, change: jobcontrol::Change) {
        let Some(leader) = self.tasks.leader(process) else { return };
        let Some((held, child)) = self.tasks.thread(leader) else { return };
        let (identity, ticks) = (held.identity(&child.strand.own), low32(held.account.own.ticks()));
        self.notify(caller, identity, ticks, change);
    }

    /// 番号と利用者が `child` の子の変化 `change` を、その親に知らせる。
    fn notify(&mut self, caller: Option<&mut Task<M::Cpu>>, child: Identity, ticks: u32, change: jobcontrol::Change) {
        let (code, status) = change.child();
        let cause = Cause::Child { code, process: child.process, user: child.user, status, ticks };
        if let Some(task) = caller
            && task.process.number() == child.parent
        {
            hear(&mut task.process.handlers, &mut task.signals, cause);
        } else if let Some(leader) = self.tasks.leader(child.parent)
            && let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(leader)
        {
            hear(&mut held.handlers, &mut entry.strand.signals, cause);
        }
    }

    /// 表から外れているスレッド `task` のプロセスを `signal` で止めて、表へ戻し、親に知らせる。
    fn halt(&mut self, mut task: Task<M::Cpu>, signal: Signal) {
        let stopped = task.process.job.stop(signal);
        let (identity, ticks) = (task.process.identity(&task.own), low32(task.process.account.own.ticks()));
        self.tasks.put(task, Run::Ready);
        if stopped {
            self.notify(None, identity, ticks, jobcontrol::Change::Stopped(signal));
        }
    }

    /// 時刻の来たタイマーを鳴らして、SIGALRM を残す。鳴れば真。
    fn ring(&mut self, thread: u32, now: u64) -> Result<bool, End> {
        let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(thread) else { return Ok(false) };
        let suspended = entry.run == Run::Suspended;
        if !held.timer.ring(now) {
            return Ok(false);
        }
        schedule::post(&mut held.handlers, &mut entry.strand.signals, suspended, Signal::ALARM, Cause::Kernel, Queue::Process).map_err(|_| state("SIGALRM を残せない"))?;
        Ok(true)
    }

    /// 呼び出しを待つスレッド `thread` に止めるシグナルが次に届くなら、呼び出しを中断せずに止める。続けば、呼び出しは続きから。止めたか。
    fn stop_sleeper(&mut self, thread: u32) -> bool {
        let Some((held, entry)) = self.tasks.thread(thread) else { return false };
        if !matches!(entry.run, Run::Waiting(_) | Run::Blocked(_)) || held.job.halted().is_some() {
            return false;
        }
        let member = held.member();
        let Some(signal) = self.tasks.take_stop(thread) else { return false };
        if signal != Signal::STOP && groups::orphaned(&self.members_alive(None), member.group) {
            return false;
        }
        let Some(job) = self.tasks.job(member.process) else { return false };
        job.stop(signal);
        self.tell_parent(None, member.process, jobcontrol::Change::Stopped(signal));
        true
    }

    /// 端末の止めるシグナル (SIGSTOP の他) は、親の居ないグループでは捨てる。
    fn discards_stop(&self, task: &Task<M::Cpu>, signal: Signal) -> bool {
        signal != Signal::STOP && groups::orphaned(&self.members_alive(Some(task.process.member())), task.process.member().group)
    }

    /// 終わっていないプロセスと、実行の外の親。`extra` は表から外れているプロセス。
    fn members_alive(&self, extra: Option<Member>) -> Vec<Member> {
        let mut members = Vec::new();
        self.tasks.living_members(&mut members);
        members.extend(extra);
        members.push(self.outer);
        members
    }

    /// 親の居るグループの番号。`extra` は表から外れているプロセス。
    fn attached_groups(&self, extra: Option<Member>) -> Vec<u32> {
        let members = self.members_alive(extra);
        let mut attached = Vec::new();
        for member in &members {
            if !groups::orphaned(&members, member.group) {
                attached.push(member.group);
            }
        }
        attached.sort_unstable();
        attached.dedup();
        attached
    }

    /// `attached` のグループのうち、親が居なくなって止まったプロセスのあるものに、SIGHUP と SIGCONT を送る。
    fn hang_up(&mut self, attached: &[u32]) {
        let members = self.members_alive(None);
        for &group in attached {
            if !groups::orphaned(&members, group) {
                continue;
            }
            let mut inside = Vec::new();
            let mut halted = false;
            for member in &members {
                if member.group == group {
                    inside.push(member.process);
                    halted |= match self.tasks.get(member.process) {
                        Some(slot) => slot.state().is_some_and(|held| held.job.halted().is_some()),
                        None => false,
                    };
                }
            }
            if !halted {
                continue;
            }
            for process in inside {
                let Some(leader) = self.tasks.leader(process) else { continue };
                let Some(table::Held { state: held, entry: other }) = self.tasks.thread_mut(leader) else { continue };
                // (カーネルが送るので、送ったプロセスは 0)
                for signal in [Signal::HANG_UP, Signal::CONTINUE] {
                    match other.strand.signals.post(&mut held.handlers, signal, Cause::Sent { process: 0, user: 0 }, Queue::Process) {
                        Sent::Ends | Sent::Passed | Sent::Full => {}
                    }
                }
                held.job.resume();
            }
        }
    }

    /// 終わるプロセス `pid` の子は番号 1 の子になる。受け取られていない終わり方は捨てる。
    fn orphan<S: Store>(&mut self, disk: &mut Disk<S>, pid: u32) -> Result<(), End> {
        for child in self.tasks.processes() {
            let ended = match self.tasks.get_mut(child) {
                Some(Slot::Live(process)) => {
                    if process.state.member().parent == pid {
                        process.state.adopted();
                    }
                    None
                }
                Some(Slot::Zombie(zombie)) => Some(zombie.process.member().parent),
                Some(Slot::Lent(_)) | None => None,
            };
            if ended == Some(pid) {
                self.tasks.remove(child);
                disk.files.forget(sake_files::Process(child)).map_err(broken)?;
            }
        }
        Ok(())
    }

    /// 番号 `after` の次から順に、進められるプロセスを探して順番を渡す。待っているものは、答えが決まれば進められる。途中で待つ呼び出しは、順番ごとに
    /// 続ける。進められるものが一つも残っていなければ、始めのプロセスの終わり方。
    ///
    /// # 契約
    /// - 拒む: 残ったプロセスのどれも進めなければ、待っている呼び出しの扱わない使い方
    /// - 後: 順番の来たプロセスは実行待ちで、ファイルもそのプロセスのもの。全て終わっていれば始めのプロセスの終わり方 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, host, input, disk — 途中まで進めて止まる (実行は終わる)
    fn schedule<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options, after: u32) -> Result<Progress, End> {
        let active = self.active();
        self.load.advance(Passed { now: host.now().nanos(), active });
        loop {
            let order = self.turns.rotated(schedule::turns(self.tasks.threads().into_iter(), after));
            // 順番を渡せなくても、何かが進んだか。
            let mut moved = false;
            let now = host.now().nanos();
            for thread in order {
                self.tasks.defer(thread);
                moved |= self.ring(thread, now)?;
                moved |= self.stop_sleeper(thread);
                let (ready, process) = match self.tasks.thread(thread) {
                    Some((held, _)) if held.job.halted().is_some() => continue,
                    Some((held, entry)) => (
                        match entry.run {
                            Run::Ready | Run::Blocked(_) => true,
                            Run::Waiting(wanted) => entry.strand.signals.interrupting(&held.handlers).is_some() || self.reap(held.number(), held.member().group, wanted) != Reap::Wait,
                            Run::Suspended => false,
                        },
                        held.number(),
                    ),
                    None => continue,
                };
                if !ready {
                    continue;
                }
                disk.files.switch(sake_files::Process(process)).map_err(broken)?;
                if thread != self.running {
                    self.switches = self.switches.saturating_add(1);
                }
                self.running = thread;
                self.used = 0;
                match self.tasks.take(thread) {
                    Some((task, Run::Ready)) => {
                        self.tasks.put(task, Run::Ready);
                        return Ok(Progress::Ran);
                    }
                    Some((mut task, Run::Waiting(wanted))) => {
                        // (終わった子があれば受け取る。無ければ、届いたシグナルが中断する)
                        if let Some(value) = self.collect(memories, &mut task, disk, wanted)? {
                            Self::answer(memories, &mut task, value)?;
                        } else {
                            let restarts = task.signals.interrupting(&task.process.handlers).ok_or(state("決まった答えが無い"))?;
                            Self::interrupted(memories, &mut task, restarts, Interruption::Restartable)?;
                        }
                        self.tasks.put(task, Run::Ready);
                        return Ok(Progress::Ran);
                    }
                    Some((mut task, Run::Blocked(pending))) => match self.call(memories, &mut task, host, input, disk, (options, pending.request, Some(pending.waits)))? {
                        Step::Again => {
                            self.tasks.put(task, Run::Ready);
                            return Ok(Progress::Ran);
                        }
                        Step::Block(again) => {
                            moved |= again.waits.done != pending.waits.done;
                            self.tasks.put(task, Run::Blocked(again));
                        }
                        Step::Over(end) => {
                            moved = true;
                            self.over(memories, disk, process, task, end)?;
                        }
                        Step::Wait(_) | Step::Suspend | Step::Halt(_) | Step::Left(_) => return Err(state("続けた呼び出しが子を待ったか、止まったか、終わった")),
                    },
                    Some((_, Run::Suspended)) | None => return Err(state("進められないプロセスを選んだ")),
                }
            }
            if !moved {
                // (ホストの相手がいれば、呼ぶ側が答えるまで進めないことがある)
                // (外との接続は、時刻を待つ呼び出しがあっても、呼ぶ側が内容を運ばないと進まない)
                if options.yields && (self.starved(input)? || (disk.files.hosting() && self.answerable()) || (disk.files.networking() && self.tasks.blocked())) {
                    return Ok(Progress::Waiting);
                }
                if !self.idle(host, input)? {
                    break;
                }
                // (待っていた間は、どれも動いていない)
                self.load.advance(Passed { now: host.now().nanos(), active: 0 });
            }
        }
        // 始めのプロセスが終わった後に残るのは、誰にも起こされないプロセス (待ち受けるだけの常駐など) で、
        // もう何も書かないので、結果は始めのプロセスの終わり方。
        if let Some(end) = self.ended.take() {
            return Ok(Progress::Over(end));
        }
        // (止まったプロセスを続けるものは、もう居ない)
        if let Some(signal) = self.tasks.halted() {
            return Err(End::Unsupported(Unsupported::Stop(signal)));
        }
        if let Some(pending) = self.tasks.pending() {
            return Err(End::Unsupported(Unsupported::Use { call: pending.request.number, case: pending.waits.case }));
        }
        if self.tasks.alive().is_some() {
            return Err(state("全てのプロセスが待っている"));
        }
        Err(state("始めのプロセスの終わり方が無い"))
    }

    /// ホストの相手が答えれば進めうるか: 途中で待つ呼び出しがあり、時刻を待つものは無い。
    fn answerable(&self) -> bool {
        matches!(self.tasks.awaited(), Idle::Input(None) | Idle::Never) && self.tasks.blocked()
    }

    /// どのプロセスも進めず、時刻を待つものも無く、待つ入力がまだ届いていないか。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければ `End::Host`
    /// - 後: 呼ぶ側が入力を用意するまで進めなければ真
    fn starved<I: Input>(&self, input: &mut I) -> Result<bool, End> {
        Ok(match self.tasks.awaited() {
            Idle::Input(None) => input.wait(Some(Span::from_nanos(0))).map_err(End::Host)? == crate::input::Arrival::Nothing,
            Idle::Input(Some(_)) | Idle::Until(_) | Idle::Never => false,
        })
    }

    /// どのプロセスも進めないとき、待っている時刻か入力まで待つ。どちらも待っていなければ偽。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければ `End::Host`
    /// - 後: 一番早い時刻になったか、入力を待つものがあれば届いた @test(processes_behave_like_linux) @test(polling_waits_for_the_input)
    fn idle<H: Clock, I: Input>(&self, host: &mut H, input: &mut I) -> Result<bool, End> {
        match self.tasks.awaited() {
            Idle::Input(until) => {
                let limit = until.map(|until| Span::from_nanos(until.nanos().saturating_sub(host.now().nanos())));
                input.wait(limit).map_err(End::Host)?;
            }
            Idle::Until(until) => host.sleep_until(until),
            Idle::Never => return Ok(false),
        }
        Ok(true)
    }

    /// 実行するファイルを入れ替える。
    ///
    /// # 契約
    /// - 拒む: 新しい空間を作れなければ `End`
    /// - 後: 前の空間は無く、新しい空間のスレッドが入口から始まるのを待っている @test(running_programs_match_linux)
    /// - 失敗: 変えうる input, self, task — 前の空間を放した後で止まる
    /// - 順序: 前の空間を放してから新しい空間を作る (同時に置くバイト数を増やさない)
    fn replace<I: Input>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, input: &mut I, loaded: Loaded, options: Options) -> Result<(), End> {
        let Loaded { program, path, arguments, environment } = loaded;
        // (他のスレッドは終わり、呼んだスレッドが長の番号になる)
        self.dismiss(memories, task)?;
        let number = task.process.number();
        if self.running == task.thread {
            self.running = number;
        }
        task.thread = number;
        task.signals.defer(None);
        let arguments: Vec<_> = arguments.iter().map(CString::as_c_str).collect();
        let environment: Vec<_> = environment.iter().map(CString::as_c_str).collect();
        let contents = Contents { path: &path, arguments: &arguments, environment: &environment, identity: task.process.identity(&task.own) };
        let serial = self.serial()?;
        task.placed = place(memories, input, &self.machine, program, contents, (options, serial))?;
        Ok(())
    }
}

/// robust futex の並びを読み書きし、待ち手を起こすメモリ。
struct Robust<'a, M: Machine> {
    memory: ProcessMemory<'a, M::Region>,
    space: ProcessId,
    futexes: &'a mut Futexes,
    /// 読み書きの間の kome の失敗。並びをたどるのをやめて、実行を止める。
    failed: Option<End>,
}

impl<M: Machine> robust::Memory for Robust<'_, M> {
    fn pointer(&mut self, at: u64) -> Option<u64> {
        let mut bytes = [0; 8];
        let field = bytes.get_mut(..M::ABI.word())?;
        if !M::ABI.reaches(at, len64(field.len())) {
            return None;
        }
        match self.memory.copy_in(at, field) {
            Ok(read) if read == field.len() => Some(u64::from_le_bytes(bytes)),
            Ok(_) => None,
            Err(end) => {
                self.failed = Some(end);
                None
            }
        }
    }

    fn word(&mut self, at: u64) -> Option<u32> {
        let mut bytes = [0; 4];
        if !M::ABI.reaches(at, 4) {
            return None;
        }
        match self.memory.copy_in(at, &mut bytes) {
            Ok(4) => Some(u32::from_le_bytes(bytes)),
            Ok(_) => None,
            Err(end) => {
                self.failed = Some(end);
                None
            }
        }
    }

    fn store(&mut self, at: u64, value: u32) -> bool {
        match self.memory.copy_out(at, &value.to_le_bytes()) {
            Ok(written) => written == 4,
            Err(end) => {
                self.failed = Some(end);
                false
            }
        }
    }

    fn wake(&mut self, at: u64) {
        // (カーネルは共有の鍵で起こす。自分だけの鍵で待つ者は起きない)
        let key = calls::shared_key(&self.memory, self.space, at);
        wake_one(self.futexes, key);
    }
}

/// カーネルがスレッドの終わりに起こすのと同じに、`key` の列の待ち手を一つ起こす。
fn wake_one(futexes: &mut Futexes, key: Key<ProcessId>) {
    let Futexes { waiters, order } = futexes;
    waiters.wake(key, Wake { wanted: 1, bitset: u32::MAX }, order);
}

/// 子が止まったか続いたことの SIGCHLD を、`signals` が望めば残す。
fn hear(handlers: &mut ProcessSignals, signals: &mut Signals, cause: Cause) {
    if handlers.hears_stops() {
        // (SIGCHLD の既定は無視なので、送って終わることは無い)
        match signals.send(handlers, Signal::CHILD, cause, Queue::Process) {
            Sent::Ends | Sent::Passed | Sent::Full => {}
        }
    }
}

/// 親に伝わる終わり方。
///
/// # 契約
/// - 拒む: プロセスの終わりでなければ内部の状態の誤り
/// - 後: 終了コードかシグナル @test(processes_behave_like_linux)
const fn exit(end: &End) -> Result<Exit, End> {
    match end {
        End::Exited(code) => Ok(Exit::Code(*code)),
        End::Signaled(signal) => Ok(Exit::Signal(*signal)),
        End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_) => Err(state("プロセスの終わりでない終わり方")),
    }
}

/// スレッドとシグナルの設定と生死から、`/proc/<番号>/stat` の一行を作る。
fn report(own: &Thread, state: &ProcessState, signals: &Signals, life: Life, threads: u64) -> Vec<u8> {
    let Member { process, parent, group, session, executed } = state.member();
    let name = own.name();
    let name = shown(&name);
    let [pending, blocked, ignored, caught] = signals.masks(&state.handlers);
    let account = state.account;
    let faults = [account.own.faults, account.children.faults];
    let ticks = [account.own.ticks(), account.children.ticks()];
    let started = state.started / TICK_NANOS;
    stat::line(&Status { process, name, life, parent, group, session, executed, faults, ticks, started, pending, blocked, ignored, caught, nice: own.niceness.value(), threads })
}

/// 名前の欄の、終わりの 0 より前。
fn shown(name: &[u8]) -> &[u8] {
    let mut length = 0_usize;
    for byte in name {
        if *byte == 0 {
            break;
        }
        length = length.saturating_add(1);
    }
    name.split_at(length).0
}

/// `status` の内容を作る。
fn describe(own: &Thread, state: &ProcessState, signals: &Signals, life: status::Life, (queued, threads): (u64, u64)) -> Vec<u8> {
    let Member { process, parent, group, session, .. } = state.member();
    let identity = state.identity(own);
    let name = own.name();
    let name = shown(&name);
    let [thread, blocked, ignored, caught] = signals.masks(&state.handlers);
    let used = state.account.own;
    status::status(&Report {
        name,
        life,
        process,
        parent,
        group,
        session,
        user: identity.user,
        user_group: identity.group,
        queued,
        queue_limit: calls::SIGNAL_QUEUE,
        signals: [thread, state.handlers.queued(), blocked, ignored, caught],
        switches: [used.voluntary, used.involuntary],
        threads,
    })
}

/// `status` に出す進み具合。
const fn told_activity(activity: Activity) -> status::Activity {
    match activity {
        Activity::Running => status::Activity::Running,
        Activity::Sleeping => status::Activity::Sleeping,
        Activity::Uninterruptible => status::Activity::Uninterruptible,
        Activity::Stopped => status::Activity::Stopped,
    }
}

/// レジスタへ戻す、失敗の答え。
fn failure(errno: Errno) -> u64 {
    u64::from(errno.number()).wrapping_neg()
}

/// ゲストへ返す答えの無い所 (プログラムを置く、作った内容を置く、プロセスを写し終える) で、ファイルの操作が失敗した理由。
///
/// # 契約
/// - 後: 置き場所の失敗 (空きの不足と入出力) はホストの失敗。他は内部の状態の誤り @test(sake-linux::dst cat)
pub(crate) const fn broken(failure: sake_files::Failure) -> End {
    use sake_files::{Failure, Refusal};
    match failure {
        Failure::Refused(Refusal::Io | Refusal::NoSpace) => End::Host(StorageError::Failed),
        Failure::Broken(what) => state(what),
        Failure::Refused(_) | Failure::Unmeasured(_) | Failure::Unnamed(_) => state("プロセスのファイル"),
    }
}
