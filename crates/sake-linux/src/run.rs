//! 実行統括: 実行ファイルを置き、kome から実行権を借りて命令を実行し、止まった理由ごとに処理する。
//!
//! 一つの実行は、スレッドが一つずつの幾つかのプロセスを持つ。`Kernel` は呼ぶ側の [`Spaces`] が持つので、他の実行と一つのカーネルを分け合える。
//!順番は番号の順に回し、同じ入力なら同じ順に進む。
//! システムコールの割り込みは [`crate::calls`]、伸びるスタックは [`crate::mman`] に渡し、プロセスを写す・待つ・終える所だけを受け持つ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use kome::{Kernel, Limits, ProcessId};
use sake_core::host::{Clock, Console, Control, StorageError};
use sake_mem::guest::len64;
use sake_files::store::Store;
use sake_process::abort::Abort;
use sake_process::space::Spaces;


use crate::abi::Abi;
use crate::calls::time::since_1970;
use sake_linux_core::futex::Order;
use crate::calls::{self, Futexes, Await};
use sake_linux_core::ipc::Namespace;
use crate::disk::Disk;
use crate::elf::{ElfError, Malformed};
use crate::program::{self, Unreadable};
use crate::groups::Member;
use sake_linux_core::robust;
use sake_linux_core::futex::{Key, Wake};
use sake_linux_core::system::Load;
use sake_linux_core::stat::{self, Activity, Life, Status};
use sake_linux_core::status::{self, Report};
use sake_linux_core::schedule::{self, Exit};
use sake_linux_core::priority::{Holder, Niceness};
use sake_linux_core::ioprio::IoPriority;
use crate::stack::Identity;
use crate::end::{Case, End, Signal, Unsupported, state};
use crate::input::Input;
use crate::machine::Machine;
use crate::mman::{Layout, ProcessMemory};
use crate::errno::Errno;
use crate::signals::{Cause, ProcessSignals, Queue, Sent, Signals};
use crate::stack::{self, Contents, Room};
use crate::thread::{ProcessState, Thread};
use crate::usage::TICK_NANOS;

mod turns;
mod dispatch;
mod control;
mod told;
mod processes;
mod reap;
mod scheduling;
mod pick;
mod described;
mod raised;
pub(crate) mod ringing;
mod table;
mod dying;
mod options;
mod report;
pub use self::options::{Options, Progress, Outcome};
use self::options::Memories;
use crate::run::table::{Lease, Pending, Placed, Strand, Table};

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
    /// System V IPC の列と組。
    ipc: Namespace,
    notify: calls::Notifiers,
    /// 次に進めるスレッドを選ぶ順。
    turns: Order,
    /// これまでに作った番地の使い方の数。次の通し番号になる。
    serials: u32,
    /// 最後に見た壁時計の秒 (共有メモリの時刻)。
    seconds: u64,
    /// 順番の来ているプロセスの番号。
    running: u32,
    /// 順番が来てから実行した命令の数。
    used: u64,
    /// 始めのプロセスの番号。
    first: u32,
    /// 始めのプロセスの親 (実行の外)。グループの判断にだけ現れる。
    outer: Member,
    /// 実行の外のプロセス (番号 1 と始めの親) の、nice 値の判断に要るもの。
    outsiders: [Holder; 2],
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
        match progress {
            Progress::Over(end) => break end,
            Progress::Dozing(until) => host.sleep_until(until),
            Progress::Ran | Progress::Waiting => {}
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
        if !Room::holds(contents, sake_linux_core::limits::StackLimit::default()) {
            return Err(End::ArgumentsTooLong);
        }
        let mut layouts = BTreeMap::new();
        let placed = place(&mut Memories { spaces, layouts: &mut layouts }, input, &machine, loaded, contents, (options, 0, sake_linux_core::limits::StackLimit::default()))?;
        let first = contents.identity.process;
        let own = Thread::new(contents.path, contents.identity);
        let mut process = ProcessState::new(contents.identity);
        process.started = host.now().nanos();
        let load = Load::new(process.started);
        let tasks = Table::of(first, process, Strand { placed, own, signals: Signals::default(), lease: Lease::Own });
        Ok(Processes { machine, tasks, layouts, futexes: Futexes::new(options.order), ipc: Namespace::default(), notify: calls::Notifiers::default(), turns: options.turns, serials: 1, seconds: 0, running: first, used: 0, first, outer: outer(contents.identity), outsiders: outsiders(contents.identity), next: first.saturating_add(1), ended: None, load, busy: 0, niced: 0, switches: 0, spawned: 1, steps: 0 })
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

/// 始めのプロセスより前から居る二つ。番号 1 は root の init で、始めの親は始めのプロセスと同じ利用者が持つ。
fn outsiders(first: Identity) -> [Holder; 2] {
    let parent = outer(first);
    [
        Holder { process: 1, group: 1, user: 0, niceness: Niceness::default(), io: IoPriority::default() },
        Holder { process: parent.process, group: parent.group, user: first.user, niceness: Niceness::default(), io: IoPriority::default() },
    ]
}

/// 新しいアドレス空間に `program` と最初のスタックを置き、入口から始まる実行待ちのスレッドを作る。
///
/// # 契約
/// - 前: 引数と環境は [`Room`] に収まる @caller
/// - 拒む: スタックと重なる実行ファイル、乱数を作れないホスト、kome の失敗と資源の上限なら `End`
/// - 後: 区画と最初のスタックだけがある空間と、そのスレッドと、入口から始まる CPU の状態 @test(running_programs_match_linux)
/// - 失敗: 変えうる input, memories — 途中まで置いて止まる
fn place<I: Input, M: Machine>(memories: &mut Memories<'_, M::Region>, input: &mut I, machine: &M, loaded: program::Read, contents: Contents<'_>, (options, serial, stack_limit): (Options, u32, sake_linux_core::limits::StackLimit)) -> Result<Placed<M::Cpu>, End> {
    let abi: Abi = M::ABI;
    let mut random = [0; 16];
    input.random(&mut random).map_err(End::Host)?;
    let process = memories.spaces.create(abi.width())?;
    memories.layouts.insert(process, Layout::new(abi, options.lowest.absent(Absent::Omitted, abi.lowest()), serial));
    let mut memory = memories.of(process)?;
    let (start, mark) = memory.place_program(loaded.program, loaded.sources)?;
    let stack = stack::initial(abi, start, contents, machine.features(), random).ok_or(End::ArgumentsTooLong)?;
    memory.place_stack(&stack, mark, stack_limit)?;
    let thread = memory.space.thread()?;
    let cpu = M::start(start.first, stack.pointer)?;
    Ok(Placed { cpu, process, thread })
}

impl<M: Machine> Processes<M> {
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
