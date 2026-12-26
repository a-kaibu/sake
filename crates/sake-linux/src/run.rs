//! 実行統括: 実行ファイルを置き、kome から実行権を借りて命令を実行し、止まった理由ごとに処理する。
//!
//! 一つの実行は、スレッドが一つずつの幾つかのプロセスを持つ。`Kernel` は呼ぶ側の [`Spaces`] が持つので、他の実行と一つのカーネルを分け合える。
//!順番は番号の順に回し、同じ入力なら同じ順に進む。
//! システムコールの割り込みは [`crate::calls`]、伸びるスタックは [`crate::mman`] に渡し、プロセスを写す・待つ・終える所だけを受け持つ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::ffi::CString;

use kome::{Instant, Kernel, Limits, ProcessId, ThreadId};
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
use sake_linux_core::futex::Order;
use crate::calls::{self, Futexes, smallest_stack, ToldRead, Interruption, Await, JobCall, Loaded, Request, SchedulerCall, Sending, Service, Sharing, Spawn};
use crate::disk::Disk;
use crate::elf::{ElfError, Malformed, Program};
use crate::program::{self, Unreadable};
use crate::groups::{self, Member, Recipient};
use sake_linux_core::jobcontrol::{self, Job};
use sake_linux_core::net;
use sake_linux_core::system::{self, Counted, Load, System, Usage, Words};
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
use crate::signals::{Cause, Change, Due, ProcessSignals, Queue, Sent, Signals};
use crate::stack::{self, Contents, Room};
use crate::thread::Thread;
use crate::usage::TICK_NANOS;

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
}

impl Default for Options {
    /// マッピングの数は Linux の既定 (vm.max_map_count) と同じ。
    fn default() -> Options {
        Options { step_limit: 1_000_000_000, limits: Limits::DEFAULT.with_mappings(65_530).with_backings(65_530), lowest: None, slice: SLICE, yields: false, order: Order::Arrival }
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

/// 置いた実行ファイルと、それを動かすスレッド。
struct Placed<C> {
    cpu: C,
    process: ProcessId,
    thread: ThreadId,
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

/// 一つのプロセス。
struct Task<C> {
    placed: Placed<C>,
    own: Thread,
    /// プロセスのシグナルの動作。
    handlers: ProcessSignals,
    signals: Signals,
    lease: Lease,
    /// ジョブ制御の様子。
    job: Job,
}

/// 親を止めて作ったプロセスが、メモリを手放すときに親へ返すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lease {
    /// 自分のメモリを持ち、待っている親は無い。
    Own,
    /// 自分のメモリを持ち、番号 `parent` が待っている。
    Waited { parent: u32 },
    /// 番号 `parent` のメモリを使っていて、その親が待っている。
    Borrowed { parent: u32 },
}

/// 番号ごとのプロセスの様子。
enum Entry<C> {
    /// 順番が来れば進める。
    Ready(Task<C>),
    /// 子の終わりを待っている。
    Waiting(Task<C>, Await),
    /// 他のプロセスが進むまで、システムコールが終わらない。
    Blocked(Task<C>, Pending),
    /// 子がメモリを手放すのを待っている (vfork)。
    Suspended(Task<C>),
    /// 終わって、親が受け取るのを待っている。
    Ended { own: Thread, handlers: ProcessSignals, signals: Signals, end: End },
}

impl<C> Entry<C> {
    /// 終わっていないプロセスの置いたもの。
    const fn placed(&mut self) -> Option<&mut Placed<C>> {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => Some(&mut task.placed),
            Entry::Ended { .. } => None,
        }
    }

    /// 利用者 `user` のプロセスなら、残っているシグナルの数。
    const fn queued_by(&self, user: u32) -> usize {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => queued_of(&task.own, &task.handlers, &task.signals, user),
            Entry::Ended { own, handlers, signals, .. } => queued_of(own, handlers, signals, user),
        }
    }

    /// 終わっていないプロセスと、その進み具合。
    const fn living(&mut self) -> Option<(Activity, &mut Task<C>)> {
        match self {
            Entry::Ready(task) => Some((Activity::Running, task)),
            Entry::Waiting(task, _) | Entry::Blocked(task, _) => Some((Activity::Sleeping, task)),
            Entry::Suspended(task) => Some((Activity::Uninterruptible, task)),
            Entry::Ended { .. } => None,
        }
    }

    /// 終わっていないプロセス。
    const fn task(&mut self) -> Option<&mut Task<C>> {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => Some(task),
            Entry::Ended { .. } => None,
        }
    }

    /// このプロセスのスレッド。終わって受け取られていないものも持つ。
    const fn thread(&self) -> &Thread {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => &task.own,
            Entry::Ended { own, .. } => own,
        }
    }

    /// グループの判断に要る、番号の組。
    const fn member(&self) -> Member {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => task.own.member(),
            Entry::Ended { own, .. } => own.member(),
        }
    }

    /// ジョブ制御で止まっていれば、止めたシグナル。
    const fn halted(&self) -> Option<Signal> {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => task.job.halted(),
            Entry::Ended { .. } => None,
        }
    }

    /// 終わっていないプロセスのシグナルの設定。
    const fn signals(&mut self) -> Option<(&mut ProcessSignals, &mut Signals)> {
        match self {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => Some((&mut task.handlers, &mut task.signals)),
            Entry::Ended { .. } => None,
        }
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
    /// このシグナルで止まった。
    Halt(Signal),
}

/// シグナルを送れない理由の、扱わない使い方。
const fn unsendable(refused: schedule::Refused) -> Case {
    match refused {
        schedule::Refused::KillWaiter => Case::KillWaiter,
    }
}

/// 途中で待っているシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pending {
    request: Request,
    waits: Waits,
}

/// `siginfo_t` のバイト数。
const SIGNAL_INFORMATION: u64 = 128;

/// 一度の順番の命令の数の既定。
const SLICE: u64 = 100_000;

/// 一つの実行の、全てのプロセス。
pub struct Processes<M: Machine> {
    machine: M,
    tasks: BTreeMap<u32, Entry<M::Cpu>>,
    /// アドレス空間ごとの区画。
    layouts: BTreeMap<ProcessId, Layout>,
    /// futex の待ちの列。
    futexes: Futexes,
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
/// - 変える: disk, host, input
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
/// - 変える: disk, host, input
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
/// - 変える: host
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
        /// - 変える: spaces, host, input, disk
        /// - 失敗: 変えうる spaces, host, input, disk — 途中まで置いて止まる
    pub fn load<H: Clock, I: Input, S: Store>(spaces: &mut Spaces<M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, machine: M, contents: Contents<'_>, options: Options) -> Result<Processes<M>, End> {
        let program = disk.files.program().ok_or(state("動かすプログラムが無い"))?;
        let exe = disk.files.code(&program).map_err(broken)?;
        let loaded = program::read(&mut disk.files, &exe, M::ABI).map_err(|error| match error {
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
        let mut own = Thread::new(contents.path, contents.identity);
        own.started = host.now().nanos();
        let load = Load::new(own.started);
        let task = Task { placed, own, handlers: ProcessSignals::default(), signals: Signals::default(), lease: Lease::Own, job: Job::default() };
        let tasks = BTreeMap::from([(first, Entry::Ready(task))]);
        Ok(Processes { machine, tasks, layouts, futexes: Futexes::new(options.order), serials: 1, running: first, used: 0, first, outer: outer(contents.identity), next: first.saturating_add(1), ended: None, load, busy: 0, niced: 0, switches: 0, spawned: 1, steps: 0 })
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
/// - 変える: input, memories
/// - 失敗: 変えうる input, memories — 途中まで置いて止まる
fn place<I: Input, M: Machine>(memories: &mut Memories<'_, M::Region>, input: &mut I, machine: &M, program: Program, contents: Contents<'_>, (options, serial): (Options, u32)) -> Result<Placed<M::Cpu>, End> {
    let abi: Abi = M::ABI;
    let mut random = [0; 16];
    input.random(&mut random).map_err(End::Host)?;
    let process = memories.spaces.create(abi.width())?;
    memories.layouts.insert(process, Layout::new(abi, options.lowest.absent(Absent::Omitted, abi.lowest()), serial));
    let mut memory = memories.of(process)?;
    let (start, mark) = memory.place_program(program)?;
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
    /// - 変える: self, spaces, host, input, disk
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
        if !matches!(self.tasks.get(&pid), Some(Entry::Ready(_))) {
            return self.schedule(memories, host, input, disk, options, pid);
        }
        let Some(Entry::Ready(mut task)) = self.tasks.remove(&pid) else {
            return Err(state("順番の来たプロセスが進められない"));
        };
        let slice = task.own.niceness.slice(options.slice);
        let left = remaining(host, Spent { steps: self.steps, limit: options.step_limit })?.min(slice.saturating_sub(self.used).max(1));
        match self.step(memories, &mut task, host, input, disk, (options, left))? {
            Step::Again => {
                if self.used >= slice && self.tasks.values().any(|entry| matches!(entry, Entry::Ready(_))) {
                    task.own.account.own.involuntary = task.own.account.own.involuntary.saturating_add(1);
                }
                self.tasks.insert(pid, Entry::Ready(task));
                if self.used < slice {
                    return Ok(Progress::Ran);
                }
            }
            Step::Wait(wanted) => {
                task.own.account.own.voluntary = task.own.account.own.voluntary.saturating_add(1);
                self.tasks.insert(pid, Entry::Waiting(task, wanted));
            }
            Step::Suspend => {
                task.own.account.own.voluntary = task.own.account.own.voluntary.saturating_add(1);
                self.tasks.insert(pid, Entry::Suspended(task));
            }
            Step::Block(pending) => {
                task.own.account.own.voluntary = task.own.account.own.voluntary.saturating_add(1);
                self.tasks.insert(pid, Entry::Blocked(task, pending));
            }
            Step::Over(end) => self.over(memories, disk, pid, task, end)?,
            Step::Halt(signal) => self.halt(pid, task, signal),
        }
        self.schedule(memories, host, input, disk, options, pid)
    }

    /// `task` を、`left` 個までの命令と、そこで止まった理由の処理だけ進める。
    fn step<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, host: &mut H, input: &mut I, disk: &mut Disk<S>, (options, left): (Options, u64)) -> Result<Step, End> {
        // (カーネルから命令へ戻る前に、残っているシグナルを配る)
        while let Some(due) = task.signals.due(&mut task.handlers) {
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
        task.own.account.own.time = task.own.account.own.time.saturating_add(ran);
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
                    task.own.account.own.faults = task.own.account.own.faults.saturating_add(1);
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
    /// - 変える: memories, task
    /// - 失敗: 変えうる memories, task — 枠の一部を書いた後で終わる
    fn signalled(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, mut signal: Signal, mut cause: Option<Cause>) -> Result<Option<End>, End> {
        loop {
            let Some(caught) = task.signals.catch(&mut task.handlers, signal) else { return Ok(Some(End::Signaled(signal))) };
            let mut memory = memories.of(task.placed.process)?;
            match M::deliver(&mut task.placed.cpu, &mut memory, &caught, cause)? {
                Delivered::Entered => {
                    task.signals.entered(&caught);
                    M::returned(&mut task.placed.cpu);
                    return Ok(None);
                }
                Delivered::Overflowed => {
                    if signal == Signal::SEGMENTATION {
                        task.handlers.surrender(signal);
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
    /// - 変える: self, task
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
    /// - 変える: self, task
    fn returns(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, form: Return) -> Result<Step, End> {
        let mut memory = memories.of(task.placed.process)?;
        M::returned(&mut task.placed.cpu);
        match M::resumed(&mut task.placed.cpu, &mut memory, form)? {
            Resumed::Whole(restored) => {
                task.signals.block(Change::Replace, restored.blocked);
                if let Some(stack) = restored.stack {
                    // (戻せない設定は、今のまま)
                    match task.signals.set_stack(restored.pointer, stack, smallest_stack(M::ABI)) {
                        Ok(()) | Err(_) => {}
                    }
                }
                Self::resume(memories, task)
            }
            Resumed::Broken => {
                task.handlers.surrender(Signal::SEGMENTATION);
                Ok(Step::Over(End::Signaled(Signal::SEGMENTATION)))
            }
        }
    }

    /// `task` のシステムコール `request` を処理する。`resumed` は、待っていた呼び出しを続けるときの、待った理由。
    ///
    /// # 契約
    /// - 拒む: 扱わない使い方、ホストか kome の失敗なら `End`
    /// - 後: 呼び出しの結果に従う、次の一歩 @test(processes_behave_like_linux)
    /// - 変える: self, task, host, input, disk
    /// - 失敗: 変えうる self, task, host, input, disk — 途中まで処理して止まる (実行は終わる)
    fn call<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, host: &mut H, input: &mut I, disk: &mut Disk<S>, (options, request, resumed): (Options, Request, Option<Waits>)) -> Result<Step, End> {
        if let Some(form) = M::returning(request.number) {
            return Self::returns(memories, task, form);
        }
        // (呼んでいるプロセスは、表から外れている。残っているシグナルがあれば、ホストでは待たずに中断を調べる)
        // (タイマーが掛かっていれば、待つ呼び出しは SIGALRM で中断できるように外で待つ)
        let others = self.alive().is_some() || task.signals.any_pending(&task.handlers) || task.own.timer.deadline().is_some() || options.yields;
        // (呼び出しの中でホストの時刻を待つのは、他に進むプロセスの無いときだけ。その前までは、呼んだプロセスも動いていた)
        let (now, active) = (host.now().nanos(), self.active().saturating_add(1));
        self.load.advance(now, active);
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
            Ok(None) => Service { abi: M::ABI, memory, host, input, disk, thread: &mut task.own, handlers: &mut task.handlers, signals: &mut task.signals, resumed, space: task.placed.process, futexes: &mut self.futexes, others }.call(&request)?,
            Ok(Some(value)) => calls::Outcome::Answer(value),
            Err(failure) => calls::settle(request.number, Err(failure))?,
        };
        if !others {
            self.load.advance(host.now().nanos(), 0);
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
                let child = self.spawn(memories, task, disk, spawn, host.now().nanos())?;
                M::answer(&mut task.placed.cpu, child.into());
                M::returned(&mut task.placed.cpu);
                return match spawn.sharing {
                    Sharing::Copy => Self::resume(memories, task),
                    Sharing::CopyAndWait | Sharing::Borrow => Ok(Step::Suspend),
                };
            }
            calls::Outcome::Await(wanted) => {
                return match self.collect(memories, task, disk, wanted)? {
                    Some(value) => Self::answer(memories, task, value),
                    None => match task.signals.interrupting(&task.handlers) {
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
                let Some(restarts) = task.signals.interrupting(&task.handlers) else { return Ok(Step::Block(Pending { request, waits })) };
                let memory = memories.of(task.placed.process)?;
                let otherwise = Service { abi: M::ABI, memory, host, input, disk, thread: &mut task.own, handlers: &mut task.handlers, signals: &mut task.signals, resumed: Some(waits), space: task.placed.process, futexes: &mut self.futexes, others }.interrupted(&request)?;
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
    /// - 変える: self, task
    /// - 失敗: 変えうる self, task — 結果を一部書いた後で断る
    fn scheduler(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, wanted: SchedulerCall) -> Result<Result<u64, Case>, End> {
        let caller = task.own.holder();
        let outside = |process: u32| process == 1 || process == self.outer.process;
        Ok(Ok(match wanted {
            SchedulerCall::Priority { which, who } => match Which::numbered(which, who, &caller) {
                Ok(Which::Process(process)) if outside(process) => return Ok(Err(Case::OtherProcess)),
                Ok(which) => match priority::strongest(&self.holders(task), which) {
                    Ok(value) => value,
                    Err(errno) => failure(errno),
                },
                Err(errno) => failure(errno),
            },
            SchedulerCall::SetPriority { which, who, value } => match Which::numbered(which, who, &caller) {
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
            SchedulerCall::Affinity { process, length, at } => {
                let word = match M::ABI {
                    Abi::I386 => 4,
                    Abi::Arm64 => 8,
                };
                match affinity::told(length, word) {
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
        let mut holders = vec![task.own.holder()];
        for entry in self.tasks.values() {
            holders.push(match entry {
                Entry::Ready(other) | Entry::Waiting(other, _) | Entry::Blocked(other, _) | Entry::Suspended(other) => other.own.holder(),
                Entry::Ended { own, .. } => own.holder(),
            });
        }
        holders
    }

    /// プロセス `process` の nice 値を `niceness` にする。
    fn renice(&mut self, task: &mut Task<M::Cpu>, process: u32, niceness: Niceness) {
        if process == task.own.identity().process {
            task.own.niceness = niceness;
            return;
        }
        match self.tasks.get_mut(&process) {
            Some(Entry::Ready(other) | Entry::Waiting(other, _) | Entry::Blocked(other, _) | Entry::Suspended(other)) => other.own.niceness = niceness,
            Some(Entry::Ended { own, .. }) => own.niceness = niceness,
            None => {}
        }
    }

    /// 呼んだプロセスを除く、動けるプロセスの数 (割り込めずに待つものも数える)。
    fn active(&self) -> u64 {
        let mut active = 0_u64;
        for entry in self.tasks.values() {
            if matches!(entry, Entry::Ready(_) | Entry::Suspended(_)) && entry.halted().is_none() {
                active = active.saturating_add(1);
            }
        }
        active
    }

    /// `task` の呼んだ sysinfo の様子を `at` に書き、戻す答えを返す。主記憶は一つの対応づけの上限と同じ量で、置いている内容と
    /// 根の木 (tmpfs) の使う量の残りが空いている。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: 起動からの時間・負荷・主記憶・プロセスの数 @test(processes_behave_like_linux)
    /// - 変える: self, task
    /// - 失敗: 変えうる self, task — 前の部分を書いた後で断る
    fn system<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, uptime: u64, at: u64) -> Result<u64, End> {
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
    fn usage<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &mut Disk<S>) -> Result<Usage, End> {
        let root = disk.files.volume(sake_files::Path::here(b"/")).map_err(broken)?;
        let files = root.blocks.saturating_sub(root.free).saturating_mul(PAGE_BYTES);
        // (写したプロセスと分け合う所は番号ごとに、vfork で借りたメモリは空間ごとに、一度数える)
        let mut mappings = BTreeMap::new();
        let (mut counted, mut committed) = (Vec::new(), 0_u64);
        let others = self.tasks.values_mut().filter_map(Entry::placed);
        for placed in others.chain([&mut task.placed]) {
            if counted.contains(&placed.process) {
                continue;
            }
            counted.push(placed.process);
            let memory = memories.of(placed.process)?;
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
        let others = self.tasks.values().map(|entry| match entry {
            Entry::Ready(other) | Entry::Waiting(other, _) | Entry::Blocked(other, _) | Entry::Suspended(other) => other.own.member(),
            Entry::Ended { own, .. } => own.member(),
        });
        others.chain([task.own.member(), self.outer]).collect()
    }

    /// プロセスグループとセッションの呼び出しを処理し、戻す答えを返す。
    ///
    /// # 契約
    /// - 拒む: 番号 1 のプロセスを指す呼び出しは扱わない使い方
    /// - 後: [`groups`] の判断の通り @test(groups_behave_like_linux)
    /// - 変える: self, task
    fn jobs(&mut self, task: &mut Task<M::Cpu>, wanted: JobCall) -> Result<u64, Case> {
        let members = self.members(task);
        let caller = task.own.identity().process;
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
                match groups::join(&members, caller, process, group) {
                    Ok((moved, group)) => {
                        if moved == caller {
                            task.own.join(group);
                        } else {
                            match self.tasks.get_mut(&moved) {
                                Some(Entry::Ready(other) | Entry::Waiting(other, _) | Entry::Blocked(other, _) | Entry::Suspended(other)) => other.own.join(group),
                                Some(Entry::Ended { own, .. }) => own.join(group),
                                None => return Ok(absent),
                            }
                        }
                        0
                    }
                    Err(errno) => failure(errno),
                }
            }
            JobCall::Lead => match groups::lead(&members, caller) {
                Ok(session) => {
                    task.own.lead(session);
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
    /// - 変える: self, task
    fn send(&mut self, task: &mut Task<M::Cpu>, sending: Sending) -> Result<u64, Case> {
        let sender = task.own.identity();
        let Sending { target, group, signal, directed } = sending;
        let recipient = if directed { Recipient::Process(target) } else { Recipient::numbered(target) };
        let recipients = match recipient {
            Recipient::Process(process) => {
                // (番号 1 は root のものなので、他の利用者は、番号を確かめた後で断られる)
                if process == 1 && sender.user != 0 {
                    // (番号 1 のプロセスのスレッドは、番号 1 の一つだけ)
                    if group.is_some_and(|group| group != target) {
                        return Ok(failure(Errno::NoProcess));
                    }
                    let known = signal == 0 || Signal::numbered(signal).is_some();
                    return Ok(failure(if known { Errno::NotPermitted } else { Errno::Invalid }));
                }
                if process == 1 || process == self.outer.process {
                    return Err(Case::OtherProcess);
                }
                if process == sender.process || self.tasks.contains_key(&process) { vec![process] } else { Vec::new() }
            }
            Recipient::OwnGroup | Recipient::Group(_) | Recipient::Everyone => groups::recipients(&self.members(task), sender.process, recipient),
        };
        if recipients.is_empty() || group.is_some_and(|group| group != target) {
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
            if recipient == sender.process {
                answer = schedule::post(&mut task.handlers, &mut task.signals, false, signal, cause, queue).map_err(unsendable)?;
                continue;
            }
            let Some(entry) = self.tasks.get_mut(&recipient) else { continue };
            let suspended = matches!(entry, Entry::Suspended(_));
            if let Some((handlers, signals)) = entry.signals() {
                answer = schedule::post(handlers, signals, suspended, signal, cause, queue).map_err(unsendable)?;
            }
            // (続けるシグナルと SIGKILL は、止めていても無視していても、止まったプロセスを進める)
            if (signal == Signal::CONTINUE || signal == Signal::KILL)
                && let Some(other) = entry.task()
                && other.job.resume()
                && signal == Signal::CONTINUE
            {
                continued.push(recipient);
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
    /// - 変える: self, disk, task
    /// - 失敗: 変えうる self, disk, task — 写した後で止まる
    fn tell<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, read: ToldRead, clocks: Clocks) -> Result<u64, End> {
        let ToldRead { fd, told, from, at, count } = read;
        if !M::ABI.reaches(at, count) {
            return Ok(failure(Errno::BadAddress));
        }
        let piece = match told {
            Told::Arguments(process) => {
                let Some((area, arguments)) = self.arguments(memories, task, process.0)? else { return Ok(failure(Errno::NoProcess)) };
                cmdline::piece(&area, arguments, from, count).to_vec()
            }
            Told::Environment(process) => {
                let Some((area, arguments)) = self.arguments(memories, task, process.0)? else { return Ok(failure(Errno::NoProcess)) };
                cmdline::environment(&area, arguments, from, count).to_vec()
            }
            Told::Name(_) | Told::Status(_) | Told::Report(_) | Told::Mounts(_) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::LocalSockets | Told::Fixed(_) => {
                if from == 0 || disk.files.kept(fd).is_none() {
                    let Some(line) = self.text(memories, task, disk, told, clocks)? else { return Ok(failure(Errno::NoProcess)) };
                    disk.files.keep(fd, line).map_err(broken)?;
                }
                let Some(text) = disk.files.kept(fd) else { return Err(state("写したはずの内容が無い")) };
                cmdline::part(text, from, count).to_vec()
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
    fn text<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, told: Told, clocks: Clocks) -> Result<Option<Vec<u8>>, End> {
        Ok(match told {
            Told::Arguments(_) | Told::Environment(_) => return Err(state("引数と環境の並びは全体を作らない")),
            Told::Name(process) => self.name(task, process.0),
            Told::Status(process) => self.line(memories, task, process.0)?,
            Told::Report(process) => self.report_on(memories, task, disk, process.0)?,
            Told::Mounts(_) => {
                let root = disk.files.volume(sake_files::Path::here(b"/")).map_err(broken)?;
                Some(volume::mounts(root.blocks, root.files))
            }
            Told::Processors => Some(cpuinfo::cpuinfo(&self.machine.processor())),
            Told::Memory => Some(self.usage(memories, task, disk)?.meminfo()),
            Told::Uptime => Some(system::uptime(clocks.uptime, self.busy)),
            Told::Statistics => {
                let waiting = self.tasks.values().filter(|entry| matches!(entry, Entry::Suspended(_))).count();
                let counted = Counted {
                    uptime: clocks.uptime,
                    busy: self.busy,
                    niced: self.niced,
                    booted: clocks.booted,
                    switches: self.switches,
                    started: self.spawned,
                    running: self.active().saturating_add(1).saturating_sub(len64(waiting)),
                    blocked: len64(waiting),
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
            Told::Fixed(Fixed::Modules) => Some(Vec::new()),
            Told::Fixed(Fixed::Version) => Some(system::version(calls::RELEASE, calls::BUILD)),
            Told::Fixed(Fixed::Filesystems) => Some(volume::filesystems()),
            Told::Fixed(Fixed::Tainted) => Some(b"0\n".to_vec()),
            Told::Fixed(Fixed::LogRestriction) => Some(b"1\n".to_vec()),
            Told::Fixed(Fixed::NodeName) => Some(system::setting(calls::NODE_NAME)),
            Told::Fixed(Fixed::DomainName) => Some(system::setting(calls::DOMAIN_NAME)),
            Told::Fixed(Fixed::SystemName) => Some(system::setting(calls::SYSTEM_NAME)),
            Told::Fixed(Fixed::Release) => Some(system::setting(calls::RELEASE)),
            Told::Fixed(Fixed::Build) => Some(system::setting(calls::BUILD)),
            // (ブロック装置が一つも無ければ、本物の Linux は見出しも書かない)
            Told::Fixed(Fixed::Partitions) => Some(Vec::new()),
            Told::Fixed(Fixed::Routes) => Some(net::ROUTES.to_vec()),
            Told::Load => {
                let total = len64(self.tasks.len()).saturating_add(1);
                Some(system::loadavg(self.load.levels(), self.active().saturating_add(1), total, self.next.saturating_sub(1)))
            }
        })
    }

    /// プロセス `process` の引数の文字列のあった所 ([`ProcessMemory::argument_strings`])。居なければ `None`。
    fn arguments(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, process: u32) -> Result<Option<(Vec<u8>, usize)>, End> {
        // (呼んだプロセスは、表から外れている)
        if process == task.own.identity().process {
            return Self::argument_strings(memories, &task.placed).map(Some);
        }
        let Some(mut entry) = self.tasks.remove(&process) else { return Ok(None) };
        let strings = entry.placed().map(|owner| Self::argument_strings(memories, owner));
        self.tasks.insert(process, entry);
        // (終わって受け取られていないプロセスには、引数の並びが無い)
        strings.absent(Absent::NotFound, Ok((Vec::new(), 0))).map(Some)
    }

    /// プロセス `process` の `/proc/<番号>/comm` の内容。居なければ `None`。
    fn name(&self, task: &Task<M::Cpu>, process: u32) -> Option<Vec<u8>> {
        let name = if process == task.own.identity().process {
            task.own.name()
        } else {
            self.tasks.get(&process)?.thread().name()
        };
        let mut text = name.split(|byte| *byte == 0).next().absent_default(Absent::Empty).to_vec();
        text.push(b'\n');
        Some(text)
    }

    /// プロセス `process` の `/proc/<番号>/stat` の一行。居なければ `None`。
    fn line(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, process: u32) -> Result<Option<Vec<u8>>, End> {
        if process == task.own.identity().process {
            return Self::living(memories, task, Activity::Running).map(Some);
        }
        let Some(mut entry) = self.tasks.remove(&process) else { return Ok(None) };
        let line = if let Entry::Ended { own, handlers, signals, end } = &entry {
            exit(end).map(|exit| report(own, handlers, signals, Life::Ended(exit)))
        } else if let Some((activity, other)) = entry.living() {
            Self::living(memories, other, activity)
        } else {
            Err(state("終わったプロセスでも、終わっていないプロセスでもない"))
        };
        self.tasks.insert(process, entry);
        line.map(Some)
    }

    /// 番号 `process` の `status` の内容。居なければ `None`。
    fn report_on<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, process: u32) -> Result<Option<Vec<u8>>, End> {
        // (残っているシグナルの数は、利用者ごとに数える)
        let user = task.own.identity().user;
        let mut queued = len64(task.signals.queued(&task.handlers));
        for entry in self.tasks.values() {
            queued = queued.saturating_add(len64(entry.queued_by(user)));
        }
        if process == task.own.identity().process {
            return Self::reported(memories, task, disk, status::Activity::Running, queued).map(Some);
        }
        let Some(mut entry) = self.tasks.remove(&process) else { return Ok(None) };
        let text = if let Entry::Ended { own, handlers, signals, .. } = &entry {
            Ok(describe(own, handlers, signals, status::Life::Ended, queued))
        } else if let Some((activity, other)) = entry.living() {
            let activity = match activity {
                Activity::Running => status::Activity::Running,
                Activity::Sleeping => status::Activity::Sleeping,
                Activity::Uninterruptible => status::Activity::Uninterruptible,
                Activity::Stopped => status::Activity::Stopped,
            };
            Self::reported(memories, other, disk, activity, queued)
        } else {
            Err(state("終わったプロセスでも、終わっていないプロセスでもない"))
        };
        self.tasks.insert(process, entry);
        text.map(Some)
    }

    /// 終わっていないプロセス `task` の `status` の内容。
    fn reported<S: Store>(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, activity: status::Activity, queued: u64) -> Result<Vec<u8>, End> {
        let process = task.own.identity().process;
        let Some((umask, descriptors)) = disk.files.holdings(sake_files::Process(process)) else { return Err(state("生きているプロセスの記述子の表が無い")) };
        let (sizes, text) = memories.of(task.placed.process)?.sizes()?;
        let activity = if task.job.halted().is_some() { status::Activity::Stopped } else { activity };
        let life = status::Life::Alive { activity, umask, descriptors, sizes, text };
        Ok(describe(&task.own, &task.handlers, &task.signals, life, queued))
    }

    /// 終わっていないプロセス `task` の一行。
    fn living(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, activity: Activity) -> Result<Vec<u8>, End> {
        let memory = memories.of(task.placed.process)?.measures()?;
        let activity = if task.job.halted().is_some() { Activity::Stopped } else { activity };
        Ok(report(&task.own, &task.handlers, &task.signals, Life::Alive(activity, memory)))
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

    /// `parent` から `spawn` の分け方でプロセスを作り、その番号を返す。
    ///
    /// # 契約
    /// - 拒む: 資源の上限と kome の失敗なら `End`
    /// - 後: 子は親のメモリ (写すなら、分け合う所の他は写し)・記述子・シグナルの設定で、0 の答えから続ける @test(processes_behave_like_linux)
    /// - 変える: self, disk, parent
    /// - 失敗: 変えうる self, disk, parent — 途中まで作って止まる (実行は終わる)
    fn spawn<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, parent: &Task<M::Cpu>, disk: &mut Disk<S>, spawn: Spawn, now: u64) -> Result<u32, End> {
        let mut pid = self.next;
        while self.tasks.contains_key(&pid) || pid == self.running {
            pid = pid.checked_add(1).ok_or(state("プロセスの番号が尽きた"))?;
        }
        self.next = pid.checked_add(1).ok_or(state("プロセスの番号が尽きた"))?;
        self.spawned = self.spawned.saturating_add(1);
        let number = pid.to_le_bytes();
        let waiter = parent.own.identity().process;
        let mut memory = memories.of(parent.placed.process)?;
        // (番号を書けない番地でも、Linux は子を作る)
        if let Some(at) = spawn.parent_id_at {
            memory.copy_out(at, &number)?;
        }
        let (process, lease) = match spawn.sharing {
            Sharing::Borrow => (parent.placed.process, Lease::Borrowed { parent: waiter }),
            Sharing::Copy | Sharing::CopyAndWait => {
                memory.fill_shared()?;
                let layout = memory.layout.clone();
                let process = memories.spaces.fork(parent.placed.process, M::ABI.width(), |at| layout.is_shared(at))?;
                memories.layouts.insert(process, layout.copied(self.serial()?));
                let lease = if spawn.sharing == Sharing::Copy { Lease::Own } else { Lease::Waited { parent: waiter } };
                (process, lease)
            }
        };
        let mut cpu = parent.placed.cpu.clone();
        M::answer(&mut cpu, 0);
        M::returned(&mut cpu);
        if spawn.stack != 0 {
            M::set_pointer(&mut cpu, spawn.stack)?;
        }
        let thread = memories.spaces.of(process).thread()?;
        let placed = Placed { cpu, process, thread };
        let mut own = parent.own.forked(pid, spawn.cleared_at);
        own.started = now;
        if spawn.sharing == Sharing::Borrow {
            // (同じメモリの子には、届けたやり直せる区間は引き継がれない)
            own.unregister();
        }
        let mut handlers = parent.handlers.forked();
        let signals = parent.signals.forked();
        if spawn.resets_handlers {
            handlers.reset();
        }
        let child = Task { placed, own, handlers, signals, lease, job: Job::default() };
        if let Some(at) = spawn.child_id_at {
            memories.of(process)?.copy_out(at, &number)?;
        }
        disk.fork(sake_files::Process(pid)).map_err(broken)?;
        self.tasks.insert(pid, Entry::Ready(child));
        Ok(pid)
    }

    /// `task` の使っていたメモリを手放す。待っている親があれば、進められるようにする。
    ///
    /// # 契約
    /// - 拒む: kome の失敗か、待っている親が無ければ `End`
    /// - 後: 自分のメモリは無くなる。借りたメモリは、覚えた番地に 0 を書き、区画の変化とともに親へ返る @test(processes_behave_like_linux)
    /// - 変える: self, task
    /// - 失敗: 変えうる self, task — 途中まで放して止まる (実行は終わる)
    fn release(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>) -> Result<(), End> {
        let resident = memories.spaces.of(task.placed.process).resident()?;
        task.own.account.own.peak = task.own.account.own.peak.max(resident);
        let cleared_at = task.own.release();
        let parent = match std::mem::replace(&mut task.lease, Lease::Own) {
            Lease::Own => return memories.finish(task.placed.process),
            Lease::Waited { parent } => {
                memories.finish(task.placed.process)?;
                parent
            }
            Lease::Borrowed { parent } => {
                let mut memory = memories.of(task.placed.process)?;
                if cleared_at != 0 {
                    // (書けない番地でも、Linux は手放す)
                    memory.copy_out(cleared_at, &0_u32.to_le_bytes())?;
                }
                memory.space.end_thread(task.placed.thread)?;
                parent
            }
        };
        let Some(Entry::Suspended(waiting)) = self.tasks.remove(&parent) else { return Err(state("子を待つ親が無い")) };
        Self::resume(memories, &waiting)?;
        self.tasks.insert(parent, Entry::Ready(waiting));
        Ok(())
    }

    /// 番号 `pid` のプロセスの子のうち、`wanted` が指すものの番号と、知らせることのある様子。
    fn children(&self, pid: u32, own_group: u32, wanted: Await) -> impl Iterator<Item = (u32, bool)> {
        self.tasks.iter().filter_map(move |(child, entry)| {
            // (受け取れるかは、終わったか、頼む変化があるか)
            let (member, ended, changed) = match entry {
                Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => (task.own.member(), false, task.job.unreported(wanted.stops, wanted.continues).is_some()),
                Entry::Ended { own, .. } => (own.member(), true, false),
            };
            // (終わった子を知らせない頼みには、終わった子は当たらない)
            let shown = !ended || wanted.information.is_none_or(|information| information.exited);
            let chosen = wanted.child.covers(&member, pid, own_group) && !wanted.cloned_only && shown;
            chosen.then_some((*child, ended || changed))
        })
    }

    /// 番号 `pid` (グループ `own_group`) のプロセスの、`wanted` への今の答え。
    fn reap(&self, pid: u32, own_group: u32, wanted: Await) -> Reap {
        schedule::reap(self.children(pid, own_group, wanted), wanted.at_once)
    }

    /// `wanted` の答えが決まれば、終わった子を一つ受け取って答える。まだ待つなら `None`。
    ///
    /// # 契約
    /// - 後: 終わった子があれば、番号の小さい子を除いて終わり方を書き、番号。当たる子が無ければ ECHILD、待たない頼みなら 0 @test(processes_behave_like_linux)
    /// - 変える: self, disk, task
    /// - 失敗: 変えうる self, disk, task — 子を除いた後で止まる
    fn collect<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, wanted: Await) -> Result<Option<u64>, End> {
        let Identity { process: pid, process_group: own, .. } = task.own.identity();
        let child = match self.reap(pid, own, wanted) {
            Reap::Take(child) => child,
            Reap::NoChild => return Self::unanswered(memories, task, wanted, failure(Errno::NoChild)).map(Some),
            Reap::Nothing => return Self::unanswered(memories, task, wanted, 0).map(Some),
            Reap::Wait => return Ok(None),
        };
        let kept = wanted.information.is_some_and(|information| information.kept);
        let (word, (code, status), user, usage) = match self.tasks.get_mut(&child) {
            Some(Entry::Ended { own: ended, end, .. }) => {
                let waited = (exit(end)?.word(), exit(end)?.child(), ended.identity().user, ended.account.whole());
                // (残す頼みなら、子はそのままで、使った量も足さない)
                if !kept {
                    self.tasks.remove(&child);
                    task.own.account.children = task.own.account.children.joined(waited.3);
                    disk.files.forget(sake_files::Process(child)).map_err(broken)?;
                }
                waited
            }
            Some(entry) => {
                let other = entry.task().ok_or(state("知らせる子が無い"))?;
                let change = other.job.unreported(wanted.stops, wanted.continues).ok_or(state("知らせる変化が無い"))?;
                if !kept {
                    other.job.reported();
                }
                (change.word(), change.child(), other.own.identity().user, other.own.account.whole())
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
    /// - 変える: self, disk
    /// - 失敗: 変えうる self, disk — 途中まで放して止まる (実行は終わる)
    fn over<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, disk: &mut Disk<S>, pid: u32, mut task: Task<M::Cpu>, end: End) -> Result<(), End> {
        self.release(memories, &mut task)?;
        self.futexes.waiters.leave(pid);
        let attached = self.attached_groups(Some(task.own.member()));
        let alive = self.alive();
        if let Some(next) = alive {
            disk.files.exit(sake_files::Process(next)).map_err(broken)?;
        }
        self.orphan(disk, pid)?;
        self.hang_up(&attached);
        if pid == self.first {
            self.ended = Some(end);
            return Ok(());
        }
        let identity = task.own.identity();
        let parent = identity.parent;
        let kept = match self.tasks.get_mut(&parent) {
            Some(Entry::Ready(other) | Entry::Waiting(other, _) | Entry::Blocked(other, _) | Entry::Suspended(other)) => {
                let (code, value) = exit(&end)?.child();
                let ticks = low32(task.own.account.own.ticks());
                // (SIGCHLD の既定は無視なので、送って終わることは無い)
                match other.signals.send(&mut other.handlers, Signal::CHILD, Cause::Child { code, process: pid, user: identity.user, status: value, ticks }, Queue::Process) {
                    Sent::Ends | Sent::Passed | Sent::Full => {}
                }
                other.handlers.keeps_children()
            }
            Some(Entry::Ended { .. }) | None => false,
        };
        if kept {
            self.tasks.insert(pid, Entry::Ended { own: task.own, handlers: task.handlers, signals: task.signals, end });
        } else if alive.is_some() {
            disk.files.forget(sake_files::Process(pid)).map_err(broken)?;
        }
        Ok(())
    }

    /// プロセス `process` が止まるか続いたことを、親に SIGCHLD で知らせる。`caller` は表から外れている呼んだプロセス。
    fn tell_parent(&mut self, caller: Option<&mut Task<M::Cpu>>, process: u32, change: jobcontrol::Change) {
        let Some(child) = self.tasks.get_mut(&process).and_then(Entry::task) else { return };
        let (identity, ticks) = (child.own.identity(), low32(child.own.account.own.ticks()));
        self.notify(caller, identity, ticks, change);
    }

    /// 番号と利用者が `child` の子の変化 `change` を、その親に知らせる。
    fn notify(&mut self, caller: Option<&mut Task<M::Cpu>>, child: Identity, ticks: u32, change: jobcontrol::Change) {
        let (code, status) = change.child();
        let cause = Cause::Child { code, process: child.process, user: child.user, status, ticks };
        if let Some(task) = caller
            && task.own.identity().process == child.parent
        {
            hear(&mut task.handlers, &mut task.signals, cause);
        } else if let Some(entry) = self.tasks.get_mut(&child.parent)
            && let Some((handlers, signals)) = entry.signals()
        {
            hear(handlers, signals, cause);
        }
    }

    /// 表から外れているプロセス `task` (番号 `pid`) を `signal` で止めて、表へ戻し、親に知らせる。
    fn halt(&mut self, pid: u32, mut task: Task<M::Cpu>, signal: Signal) {
        let stopped = task.job.stop(signal);
        let (identity, ticks) = (task.own.identity(), low32(task.own.account.own.ticks()));
        self.tasks.insert(pid, Entry::Ready(task));
        if stopped {
            self.notify(None, identity, ticks, jobcontrol::Change::Stopped(signal));
        }
    }

    /// 時刻の来たタイマーを鳴らして、SIGALRM を残す。鳴れば真。
    fn ring(&mut self, pid: u32, now: u64) -> Result<bool, End> {
        let Some(entry) = self.tasks.get_mut(&pid) else { return Ok(false) };
        let suspended = matches!(entry, Entry::Suspended(_));
        let Some(task) = entry.task() else { return Ok(false) };
        if !task.own.timer.ring(now) {
            return Ok(false);
        }
        schedule::post(&mut task.handlers, &mut task.signals, suspended, Signal::ALARM, Cause::Kernel, Queue::Process).map_err(|_| state("SIGALRM を残せない"))?;
        Ok(true)
    }

    /// 呼び出しを待つプロセス `pid` に止めるシグナルが次に届くなら、呼び出しを中断せずに止める。続けば、呼び出しは続きから。止めたか。
    fn stop_sleeper(&mut self, pid: u32) -> bool {
        let Some(entry) = self.tasks.get_mut(&pid) else { return false };
        if !matches!(entry, Entry::Waiting(..) | Entry::Blocked(..)) || entry.halted().is_some() {
            return false;
        }
        let member = entry.member();
        let Some(signal) = entry.task().and_then(|task| task.signals.take_stop(&mut task.handlers)) else { return false };
        if signal != Signal::STOP && groups::orphaned(&self.members_alive(None), member.group) {
            return false;
        }
        let Some(entry) = self.tasks.get_mut(&pid) else { return false };
        if let Some(task) = entry.task() {
            task.job.stop(signal);
        }
        self.tell_parent(None, pid, jobcontrol::Change::Stopped(signal));
        true
    }

    /// 端末の止めるシグナル (SIGSTOP の他) は、親の居ないグループでは捨てる。
    fn discards_stop(&self, task: &Task<M::Cpu>, signal: Signal) -> bool {
        signal != Signal::STOP && groups::orphaned(&self.members_alive(Some(task.own.member())), task.own.member().group)
    }

    /// 終わっていないプロセスと、実行の外の親。`extra` は表から外れているプロセス。
    fn members_alive(&self, extra: Option<Member>) -> Vec<Member> {
        let others = self.tasks.values().filter_map(|entry| match entry {
            Entry::Ready(other) | Entry::Waiting(other, _) | Entry::Blocked(other, _) | Entry::Suspended(other) => Some(other.own.member()),
            Entry::Ended { .. } => None,
        });
        others.chain(extra).chain([self.outer]).collect()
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
                    halted |= match self.tasks.get(&member.process) {
                        Some(entry) => entry.halted().is_some(),
                        None => false,
                    };
                }
            }
            if !halted {
                continue;
            }
            for process in inside {
                let Some(other) = self.tasks.get_mut(&process).and_then(Entry::task) else { continue };
                // (カーネルが送るので、送ったプロセスは 0)
                for signal in [Signal::HANG_UP, Signal::CONTINUE] {
                    match other.signals.post(&mut other.handlers, signal, Cause::Sent { process: 0, user: 0 }, Queue::Process) {
                        Sent::Ends | Sent::Passed | Sent::Full => {}
                    }
                }
                other.job.resume();
            }
        }
    }

    /// まだ終わっていないプロセスの番号の一つ。
    fn alive(&self) -> Option<u32> {
        for (pid, entry) in &self.tasks {
            if !matches!(entry, Entry::Ended { .. }) {
                return Some(*pid);
            }
        }
        None
    }

    /// 終わるプロセス `pid` の子は番号 1 の子になる。受け取られていない終わり方は捨てる。
    fn orphan<S: Store>(&mut self, disk: &mut Disk<S>, pid: u32) -> Result<(), End> {
        let numbers: Vec<u32> = self.tasks.keys().copied().collect();
        for child in numbers {
            let ended = match self.tasks.get_mut(&child) {
                Some(Entry::Ready(other) | Entry::Waiting(other, _) | Entry::Blocked(other, _) | Entry::Suspended(other)) => {
                    if other.own.identity().parent == pid {
                        other.own.adopted();
                    }
                    None
                }
                Some(Entry::Ended { own, .. }) => Some(own.identity().parent),
                None => None,
            };
            if ended == Some(pid) {
                self.tasks.remove(&child);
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
    /// - 変える: self, host, input, disk
    /// - 失敗: 変えうる self, host, input, disk — 途中まで進めて止まる (実行は終わる)
    fn schedule<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options, after: u32) -> Result<Progress, End> {
        let active = self.active();
        self.load.advance(host.now().nanos(), active);
        loop {
            let order = schedule::turns(self.tasks.keys().copied(), after);
            // 順番を渡せなくても、何かが進んだか。
            let mut moved = false;
            let now = host.now().nanos();
            for pid in order {
                moved |= self.ring(pid, now)?;
                moved |= self.stop_sleeper(pid);
                if self.tasks.get(&pid).is_some_and(|entry| entry.halted().is_some()) {
                    continue;
                }
                let ready = match self.tasks.get(&pid) {
                    Some(Entry::Ready(_) | Entry::Blocked(..)) => true,
                    Some(Entry::Waiting(task, wanted)) => {
                        let (wanted, signalled) = (*wanted, task.signals.interrupting(&task.handlers).is_some());
                        let own = task.own.identity().process_group;
                        signalled || self.reap(pid, own, wanted) != Reap::Wait
                    }
                    Some(Entry::Suspended(_) | Entry::Ended { .. }) | None => false,
                };
                if !ready {
                    continue;
                }
                disk.files.switch(sake_files::Process(pid)).map_err(broken)?;
                if pid != self.running {
                    self.switches = self.switches.saturating_add(1);
                }
                self.running = pid;
                self.used = 0;
                match self.tasks.remove(&pid) {
                    Some(Entry::Ready(task)) => {
                        self.tasks.insert(pid, Entry::Ready(task));
                        return Ok(Progress::Ran);
                    }
                    Some(Entry::Waiting(mut task, wanted)) => {
                        // (終わった子があれば受け取る。無ければ、届いたシグナルが中断する)
                        if let Some(value) = self.collect(memories, &mut task, disk, wanted)? {
                            Self::answer(memories, &mut task, value)?;
                        } else {
                            let restarts = task.signals.interrupting(&task.handlers).ok_or(state("決まった答えが無い"))?;
                            Self::interrupted(memories, &mut task, restarts, Interruption::Restartable)?;
                        }
                        self.tasks.insert(pid, Entry::Ready(task));
                        return Ok(Progress::Ran);
                    }
                    Some(Entry::Blocked(mut task, pending)) => match self.call(memories, &mut task, host, input, disk, (options, pending.request, Some(pending.waits)))? {
                        Step::Again => {
                            self.tasks.insert(pid, Entry::Ready(task));
                            return Ok(Progress::Ran);
                        }
                        Step::Block(again) => {
                            moved |= again.waits.done != pending.waits.done;
                            self.tasks.insert(pid, Entry::Blocked(task, again));
                        }
                        Step::Over(end) => {
                            moved = true;
                            self.over(memories, disk, pid, task, end)?;
                        }
                        Step::Wait(_) | Step::Suspend | Step::Halt(_) => return Err(state("続けた呼び出しが子を待ったか止まった")),
                    },
                    Some(Entry::Suspended(_) | Entry::Ended { .. }) | None => return Err(state("進められないプロセスを選んだ")),
                }
            }
            if !moved {
                // (ホストの相手がいれば、呼ぶ側が答えるまで進めないことがある)
                // (外との接続は、時刻を待つ呼び出しがあっても、呼ぶ側が内容を運ばないと進まない)
                if options.yields && (self.starved(input)? || (disk.files.hosting() && self.answerable()) || (disk.files.networking() && self.blocked())) {
                    return Ok(Progress::Waiting);
                }
                if !self.idle(host, input)? {
                    break;
                }
                // (待っていた間は、どれも動いていない)
                self.load.advance(host.now().nanos(), 0);
            }
        }
        // (止まったプロセスを続けるものは、もう居ない)
        if let Some(signal) = self.tasks.values().find_map(Entry::halted) {
            return Err(End::Unsupported(Unsupported::Stop(signal)));
        }
        for entry in self.tasks.values() {
            if let Entry::Blocked(_, pending) = entry {
                return Err(End::Unsupported(Unsupported::Use { call: pending.request.number, case: pending.waits.case }));
            }
        }
        if self.tasks.values().any(|entry| !matches!(entry, Entry::Ended { .. })) {
            return Err(state("全てのプロセスが待っている"));
        }
        self.ended.take().map(Progress::Over).ok_or(state("始めのプロセスの終わり方が無い"))
    }

    /// 途中で待っている呼び出しが、待っているもの。止められたプロセスの呼び出しは数えない。
    ///
    /// # 契約
    /// - 後: 全ての待っている呼び出しから決めた、待つもの @test(processes_behave_like_linux)
    ///
    /// 篩型で絞らない: 待つ時刻はどの値でも
    fn awaited(&self) -> Idle<Instant> {
        let calls = self.tasks.values().filter_map(|entry| match entry {
            Entry::Blocked(task, pending) if task.job.halted().is_none() => Some((pending.waits.until, pending.waits.input)),
            Entry::Blocked(..) | Entry::Ready(_) | Entry::Waiting(..) | Entry::Suspended(_) | Entry::Ended { .. } => None,
        });
        // (タイマーは、呼び出しが何を待っていても鳴る時刻に起こす)
        let timers = self.tasks.values().filter_map(|entry| match entry {
            Entry::Ready(task) | Entry::Waiting(task, _) | Entry::Blocked(task, _) | Entry::Suspended(task) => task.own.timer.deadline().map(|at| (Some(Instant::from_nanos(at)), false)),
            Entry::Ended { .. } => None,
        });
        schedule::idle::<Instant>(calls.chain(timers))
    }

    /// 途中で待つ呼び出しがあるか。
    fn blocked(&self) -> bool {
        self.tasks.values().any(|entry| matches!(entry, Entry::Blocked(task, _) if task.job.halted().is_none()))
    }

    /// ホストの相手が答えれば進めうるか: 途中で待つ呼び出しがあり、時刻を待つものは無い。
    fn answerable(&self) -> bool {
        matches!(self.awaited(), Idle::Input(None) | Idle::Never) && self.tasks.values().any(|entry| matches!(entry, Entry::Blocked(task, _) if task.job.halted().is_none()))
    }

    /// どのプロセスも進めず、時刻を待つものも無く、待つ入力がまだ届いていないか。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければ `End::Host`
    /// - 後: 呼ぶ側が入力を用意するまで進めなければ真
    /// - 変える: input
    /// - 失敗: 変えうる input — ホストの読み込みが途中で止まる
    fn starved<I: Input>(&self, input: &mut I) -> Result<bool, End> {
        Ok(match self.awaited() {
            Idle::Input(None) => input.wait(Some(Span::from_nanos(0))).map_err(End::Host)? == crate::input::Arrival::Nothing,
            Idle::Input(Some(_)) | Idle::Until(_) | Idle::Never => false,
        })
    }

    /// どのプロセスも進めないとき、待っている時刻か入力まで待つ。どちらも待っていなければ偽。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければ `End::Host`
    /// - 後: 一番早い時刻になったか、入力を待つものがあれば届いた @test(processes_behave_like_linux) @test(polling_waits_for_the_input)
    /// - 変える: host, input
    /// - 失敗: 変えうる host, input — ホストの読み込みが途中で止まる
    fn idle<H: Clock, I: Input>(&self, host: &mut H, input: &mut I) -> Result<bool, End> {
        match self.awaited() {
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
    /// - 変える: input, self, task
    /// - 失敗: 変えうる input, self, task — 前の空間を放した後で止まる
    /// - 順序: 前の空間を放してから新しい空間を作る (同時に置くバイト数を増やさない)
    fn replace<I: Input>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, input: &mut I, loaded: Loaded, options: Options) -> Result<(), End> {
        let Loaded { program, path, arguments, environment } = loaded;
        self.release(memories, task)?;
        let arguments: Vec<_> = arguments.iter().map(CString::as_c_str).collect();
        let environment: Vec<_> = environment.iter().map(CString::as_c_str).collect();
        let contents = Contents { path: &path, arguments: &arguments, environment: &environment, identity: task.own.identity() };
        let serial = self.serial()?;
        task.placed = place(memories, input, &self.machine, program, contents, (options, serial))?;
        Ok(())
    }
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
fn report(own: &Thread, handlers: &ProcessSignals, signals: &Signals, life: Life) -> Vec<u8> {
    let Member { process, parent, group, session, executed } = own.member();
    let name = own.name();
    let name = shown(&name);
    let [pending, blocked, ignored, caught] = signals.masks(handlers);
    let account = own.account;
    let faults = [account.own.faults, account.children.faults];
    let ticks = [account.own.ticks(), account.children.ticks()];
    let started = own.started / TICK_NANOS;
    stat::line(&Status { process, name, life, parent, group, session, executed, faults, ticks, started, pending, blocked, ignored, caught, nice: own.niceness.value() })
}

/// 利用者 `user` のプロセスなら、残っているシグナルの数。
const fn queued_of(own: &Thread, handlers: &ProcessSignals, signals: &Signals, user: u32) -> usize {
    if own.identity().user == user { signals.queued(handlers) } else { 0 }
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
fn describe(own: &Thread, handlers: &ProcessSignals, signals: &Signals, life: status::Life, queued: u64) -> Vec<u8> {
    let Member { process, parent, group, session, .. } = own.member();
    let identity = own.identity();
    let name = own.name();
    let name = shown(&name);
    let [thread, blocked, ignored, caught] = signals.masks(handlers);
    let used = own.account.own;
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
        signals: [thread, handlers.queued(), blocked, ignored, caught],
        switches: [used.voluntary, used.involuntary],
    })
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
