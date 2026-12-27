//! Linux のシステムコールの意味。番号と引数をどのレジスタで受け、答えをどこへ戻すかは [`crate::machine`]、番号の表は
//! [`numbers`] が持つ。番地と長さは 64 ビットで受け、構造体の中の `long` の幅は [`Abi`] で決まる。

pub(crate) use self::signal::smallest_stack;
use sake_num::{Absent, OrAbsent as _};
use sake_files::Told;
use std::ffi::CStr;

use kome::{Instant, ProcessId};
use sake_mem::guest::host_len;
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_process::space::page_down;

use sake_files::Watch;
use sake_linux_core::remap::{Asked, Stretch};
use sake_linux_core::robust;
use sake_linux_core::clone::{self, Cloning, Refused};
pub use sake_linux_core::clone::Kind;
use sake_linux_core::waiting::{self, Wanting};
pub use sake_linux_core::clone::Sharing;
use crate::abi::Abi;
pub use self::runtime::Futexes;
use crate::disk::Disk;
use crate::end::{Case, End, Signal, Unsupported};
use crate::errno::Errno;
pub use crate::groups::Wanted;
use crate::input::Input;
use crate::mman::{FileMap, Failure, ProcessMemory, Waits};
use crate::signals::Signals;
use crate::stack::Identity;
use crate::thread::{ProcessState, Thread};

mod attributes;
mod control;
mod copy;
mod epoll;
mod execute;
mod files;
mod listing;
mod netlink;
mod opening;
pub mod numbers;
mod poll;
mod privileged;
mod runtime;
pub(crate) use runtime::shared_key;
mod signal;
mod usage;
mod sleep;
mod timer;
mod socket;

pub(crate) use socket::socket_kind;
pub(crate) mod stat;
mod volume;
pub(crate) mod time;
mod touch;
mod transfer;

pub use self::execute::Loaded;
pub use self::numbers::FileCall;
use self::attributes::{Extended, Subject};
use self::time::Shape;
use sake_linux_core::time::SECOND;

/// 名乗るカーネルの版 (uname の release)。システムコールの表の大きさ [`LAST_CALL`] もこの版のもの。
pub const RELEASE: &CStr = c"6.8.0";
/// 名乗るカーネルのビルド (uname の version)。
pub const BUILD: &CStr = c"#1 SMP";
/// 名乗る OS の名前 (uname の sysname)。
pub(crate) const SYSTEM_NAME: &CStr = c"Linux";
/// 機械の名前 (uname の nodename)。
pub(crate) const NODE_NAME: &CStr = c"sake";
/// 領域の名前 (uname の domainname)。
pub(crate) const DOMAIN_NAME: &CStr = c"(none)";
/// 待っているシグナルの数の上限 (RLIMIT_SIGPENDING)。
pub(crate) const SIGNAL_QUEUE: u64 = 16_384;
/// [`RELEASE`] の最後のシステムコールの番号 (i386 と Arm64 で同じ)。これより大きい番号は ENOSYS。
const LAST_CALL: u32 = 461;
/// 一度に読み書きできる長さの上限 (MAX_RW_COUNT)。
const TRANSFER_LIMIT: u32 = 0x7FFF_F000;
/// uname の欄の長さ (終わりの 0 を含む)。
const UTS_FIELD: usize = 65;

/// 実装しているシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// exit。呼んだスレッドだけが終わる。
    Exit,
    /// exit_group。
    ExitGroup,
    /// gettid。
    ThreadNumber,
    /// read。
    Read,
    /// readv。
    ReadVector,
    /// write。
    Write,
    /// writev。
    WriteVector,
    /// brk。
    Break,
    /// mmap2 (位置はページで数える)。
    Map,
    /// mmap (位置はバイトで数える)。
    MapBytes,
    /// munmap。
    Unmap,
    /// mprotect。
    Protect,
    /// uname。
    Name,
    /// setxattr。
    SetAttribute,
    /// lsetxattr。
    SetLinkAttribute,
    /// fsetxattr。
    SetOpenAttribute,
    /// getxattr。
    Attribute,
    /// lgetxattr。
    LinkAttribute,
    /// fgetxattr。
    OpenAttribute,
    /// listxattr。
    Attributes,
    /// llistxattr。
    LinkAttributes,
    /// flistxattr。
    OpenAttributes,
    /// removexattr。
    RemoveAttribute,
    /// lremovexattr。
    RemoveLinkAttribute,
    /// fremovexattr。
    RemoveOpenAttribute,
    /// personality。
    Personality,
    /// getpid、gettid (最初のスレッドの番号はプロセスの番号)。
    Process,
    /// getppid。
    Parent,
    /// getuid・geteuid (16 ビット)。
    User16,
    /// getgid・getegid (16 ビット)。
    Group16,
    /// getuid32・geteuid32。
    User,
    /// getgid32・getegid32。
    Group,
    /// getresuid (16 ビット)。
    UserTriple16,
    /// getresgid (16 ビット)。
    GroupTriple16,
    /// getresuid32。
    UserTriple,
    /// getresgid32。
    GroupTriple,
    /// set_tid_address。
    ThreadAddress,
    /// set_robust_list。
    RobustList,
    /// ioctl。
    Control,
    /// poll。
    Poll,
    /// ppoll。
    PollFor,
    /// rt_sigaction。
    SignalAction,
    /// rt_sigprocmask。
    SignalMask,
    /// sigaltstack。
    SignalStack,
    /// rt_sigsuspend。
    SignalSuspend,
    /// sigsuspend (i386)。
    OldSignalSuspend,
    /// pause (i386)。
    Pause,
    /// rt_sigpending。
    SignalPending,
    /// getrusage。
    Usage,
    /// times。
    Times,
    /// 特権の要る呼び出し。
    Privileged(sake_linux_core::privileged::Privileged),
    /// sysinfo。
    System,
    /// getpriority。
    Priority,
    /// setpriority。
    SetPriority,
    /// sched_getaffinity。
    Affinity,
    /// sched_setaffinity。
    SetAffinity,
    /// kill。
    Kill,
    /// getpgid。
    GroupOf,
    /// getpgrp。
    OwnGroup,
    /// setpgid。
    JoinGroup,
    /// getsid。
    SessionOf,
    /// setsid。
    NewSession,
    /// tkill。
    ThreadKill,
    /// tgkill。
    ThreadGroupKill,
    /// setuid (16 ビット)。
    SetUser16,
    /// setgid (16 ビット)。
    SetGroup16,
    /// setuid32。
    SetUser,
    /// setgid32。
    SetGroup,
    /// getrandom。
    Random,
    /// i386 の getrlimit (値の上限が符号つきの 32 ビットの、古いもの)。
    OldLimit,
    /// getrlimit (i386 では ugetrlimit)。
    Limit,
    /// prlimit64。
    Limits,
    /// prctl。
    ProcessControl,
    /// rseq。
    Restartable,
    /// sendfile。
    SendFile,
    /// sendfile64。
    SendFile64,
    /// sched_yield。
    Yield,
    /// fadvise64。
    Advise,
    /// fadvise64_64。
    AdviseWide,
    /// copy_file_range。
    CopyRange,
    /// madvise。
    MemoryAdvise,
    /// msync。
    MemorySync,
    /// mremap。
    Remap,
    /// epoll_create。
    EpollCreate,
    /// epoll_create1。
    EpollOpen,
    /// epoll_ctl。
    EpollControl,
    /// epoll_wait。
    EpollWait,
    /// epoll_pwait。
    EpollPwait,
    /// time。
    Seconds,
    /// gettimeofday。
    TimeOfDay,
    /// clock_gettime (時刻の欄は `long`)。
    Clock,
    /// i386 の clock_gettime64。
    Clock64,
    /// clock_getres (時刻の欄は `long`)。
    Resolution,
    /// i386 の clock_getres_time64。
    Resolution64,
    /// alarm。
    Alarm,
    /// getitimer。
    GetTimer,
    /// setitimer。
    SetTimer,
    /// nanosleep。
    Sleep,
    /// clock_nanosleep (時刻の欄は `long`)。
    SleepClock,
    /// i386 の clock_nanosleep_time64。
    SleepClock64,
    /// getgroups (属する他のグループは無い)。
    Groups,
    /// sync (内容はいつも置き場所にある)。
    Sync,
    /// futex と futex_time64。期限の欄の形。
    Futex(Shape),
    /// syslog (カーネルの記録を読むか消す)。
    Log,
    /// execve。
    Execute,
    /// fork。
    Fork,
    /// vfork。
    VirtualFork,
    /// clone。
    Clone,
    /// clone3。
    CloneWith,
    /// waitpid。
    WaitPid,
    /// wait4。
    Wait,
    /// waitid。
    WaitId,
    /// execveat。
    ExecuteAt,
    /// 名前と記述子への操作。
    File(FileCall),
}

/// 命令がカーネルに求めること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 番号。
    pub number: u32,
    /// 引数。32 ビットのプロセスでは、上の半分は 0。
    pub arguments: [u64; 6],
    /// 呼んだスレッドのスタックポインタ。
    pub pointer: u64,
}

/// 順番と CPU の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchedulerCall {
    /// getpriority。
    Priority {
        /// 相手の指し方。
        which: u32,
        /// 相手。
        who: u32,
    },
    /// setpriority。
    SetPriority {
        /// 相手の指し方。
        which: u32,
        /// 相手。
        who: u32,
        /// nice 値。
        value: i32,
    },
    /// sched_yield。
    Yield,
    /// sched_getaffinity。
    Affinity {
        /// プロセスの番号 (0 は自分)。
        process: u32,
        /// 書く場所のバイト数。
        length: u32,
        /// 書く場所。
        at: u64,
    },
    /// sched_setaffinity。
    SetAffinity {
        /// プロセスの番号 (0 は自分)。
        process: u32,
        /// 集まりのバイト数。
        length: u32,
        /// 集まりの場所。
        at: u64,
    },
}

/// システムコールを処理した結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 引数を断る `waitid`。断っても `at` の `siginfo` には 0 を書く。
    Refusing {
        /// 理由。
        errno: Errno,
        /// `siginfo` の番地。
        at: u64,
    },
    /// 順番と CPU の呼び出しを、全てのプロセスを持つ側が行う。
    Schedule(SchedulerCall),
    /// 答えをレジスタへ戻して続ける。失敗なら errno の負の数。
    Answer(u64),
    /// プロセスが終わる。値は終了コード。
    Exit(u8),
    /// 呼んだスレッドが終わる。値は終了コード。
    Left(u8),
    /// 捕まえられないシグナルで終わる。
    Killed(Signal),
    /// 実行するファイルを入れ替えて、始めから続ける。
    Execute(Box<Loaded>),
    /// プロセスを写す。
    Spawn(Spawn),
    /// 子の終わりを受け取る。
    Await(Await),
    /// プロセスへシグナルを送る。
    Send(Sending),
    /// プロセスグループとセッションの呼び出し。
    Jobs(JobCall),
    /// 他のプロセスが進んでから、同じ呼び出しを続ける。
    Block(Waits),
    /// `/proc/<番号>` の、プロセスの様子を書いたファイルを読む。
    Told(ToldRead),
    /// 機械全体の様子 (sysinfo) を、番地に書く。全てのプロセスを知る側が答える。
    System(u64),
}

/// `/proc` の、内容を OS の層が作るファイルの読み込み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToldRead {
    /// 読む記述子。
    pub fd: i32,
    /// 読む中身。
    pub told: Told,
    /// 内容の中の位置。
    pub from: u64,
    /// 書く先。
    pub at: u64,
    /// 頼まれた長さ。
    pub count: u64,
}

/// プロセスグループとセッションの呼び出し。番号 0 は、呼んだプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobCall {
    /// グループの番号を答える。
    Group(u32),
    /// セッションの番号を答える。
    Session(u32),
    /// プロセス `process` をグループ `group` に入れる。
    Join {
        /// 入れるプロセス。
        process: u32,
        /// 入れる先のグループ。
        group: u32,
    },
    /// 新しいセッションを作る。
    Lead,
}

/// シグナルを送る頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sending {
    /// `kill` の番号 (tkill・tgkill はスレッドの番号)。
    pub target: u32,
    /// 宛先のスレッドの属するはずのプロセス (tgkill)。
    pub group: Option<u32>,
    /// シグナルの番号 (まだ確かめていない)。0 は、宛先があるかだけを調べる。
    pub signal: u32,
    /// スレッドを指して送るか (tkill・tgkill)。
    pub directed: bool,
}

/// kill(2)。
///
/// # 契約
/// - 後: 宛先は `target` (0 と負はプロセスグループ) @test(signals_are_sent_like_linux) @test(groups_behave_like_linux)
const fn kill(target: u32, signal: u32) -> Outcome {
    Outcome::Send(Sending { target, group: None, signal, directed: false })
}

/// tkill(2) と tgkill(2)。`group` は tgkill のスレッドの組。
///
/// # 契約
/// - 拒む: 0 以下の番号は EINVAL
/// - 後: 宛先のスレッドは `target` @test(signals_are_sent_like_linux)
fn thread_kill(group: Option<u32>, target: u32, signal: u32) -> Result<Outcome, Failure> {
    if target.cast_signed() <= 0 || group.is_some_and(|group| group.cast_signed() <= 0) {
        return Err(Errno::Invalid.into());
    }
    Ok(Outcome::Send(Sending { target, group, signal, directed: true }))
}

/// 作るプロセスかスレッドの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spawn {
    /// 作るもの。
    pub kind: Kind,
    /// 子がメモリを手放すときに、他に使うプロセスが残っていれば 0 を書く番地。0 なら書かない。
    pub cleared_at: u64,
    /// 子のスタックポインタ。0 なら親と同じ。
    pub stack: u64,
    /// 子の番号を親のメモリへ書く番地。
    pub parent_id_at: Option<u64>,
    /// 子の番号を子のメモリへ書く番地。
    pub child_id_at: Option<u64>,
    /// 子のスレッドの局所の場所にする値 (`tls` の引数)。
    pub thread_local: Option<u64>,
}

impl Spawn {
    /// `fork` と `vfork` の頼み。
    const fn forking(sharing: Sharing) -> Spawn {
        let kind = Kind::Process { sharing, resets_handlers: false };
        Spawn { kind, cleared_at: 0, stack: 0, parent_id_at: None, child_id_at: None, thread_local: None }
    }
}

/// 子を待つ頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Await {
    /// 待つ子。
    pub child: Wanted,
    /// 終わり方を書く番地。0 なら書かない。
    pub status_at: u64,
    /// 子の使った資源を書く番地。0 なら書かない。
    pub usage_at: u64,
    /// 終わった子が無ければ、待たずに 0 を答える。
    pub at_once: bool,
    /// 止まった子を知らせる。
    pub stops: bool,
    /// 続いた子を知らせる。
    pub continues: bool,
    /// 終了のシグナルが SIGCHLD でない子だけを待つ (そのような子は作れないので、どの子も当たらない)。
    pub cloned_only: bool,
    /// `waitid` なら、知らせを書く形。
    pub information: Option<Information>,
}

/// `waitid` の知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Information {
    /// `siginfo` を書く番地。0 なら書かない。
    pub at: u64,
    /// 終わった子を知らせる。
    pub exited: bool,
    /// 知らせた子を残す。
    pub kept: bool,
}

/// 旗の頼む作り方と番地から、作るプロセスの頼み。
///
/// # 契約
/// - 後: 旗の頼まない番地は書かない @test(processes_behave_like_linux)
const fn spawned(cloning: Cloning, stack: u64, parent_id_at: u64, child_id_at: u64, tls: u64) -> Spawn {
    let cleared_at = if cloning.clears { child_id_at } else { 0 };
    let parent_id_at = if cloning.tells_parent { Some(parent_id_at) } else { None };
    let child_id_at = if cloning.tells_child { Some(child_id_at) } else { None };
    let thread_local = if cloning.sets_tls { Some(tls) } else { None };
    Spawn { kind: cloning.kind, cleared_at, stack, parent_id_at, child_id_at, thread_local }
}

/// 作れない理由の、呼び出しの失敗。
const fn unmade(refused: Refused) -> Failure {
    match refused {
        Refused::Errno(errno) => Failure::Errno(errno),
        Refused::Unsupported => Failure::Unsupported(Case::Clone),
    }
}

/// 待たない (WNOHANG)。
const NO_HANG: u32 = 1;
/// 止まった子を知らせる (WUNTRACED)。
const UNTRACED: u32 = 2;
/// 続いた子を知らせる (WCONTINUED)。
const CONTINUED: u32 = 8;
/// wait4 の受ける旗: WNOHANG・WUNTRACED・WCONTINUED・__WNOTHREAD・__WALL・__WCLONE。
const WAIT_FLAGS: u32 = 1 | 2 | 8 | 0x2000_0000 | 0x4000_0000 | 0x8000_0000;
/// SIGCHLD でない子だけを待つ (__WCLONE)。
const CLONED: u32 = 0x8000_0000;
/// SIGCHLD の子も待つ (__WALL)。
const ALL: u32 = 0x4000_0000;

/// wait4(2) と waitpid(2)。
///
/// # 契約
/// - 拒む: 知らない旗なら EINVAL、符号を反せないグループの番号なら ESRCH
/// - 後: 番号と旗の頼み @test(processes_behave_like_linux)
const fn await_child(who: u32, status_at: u64, options: u32, usage_at: u64) -> Result<Await, Failure> {
    if options & !WAIT_FLAGS != 0 {
        return Err(Failure::Errno(Errno::Invalid));
    }
    let child = match Wanted::numbered(who) {
        Ok(child) => child,
        Err(errno) => return Err(Failure::Errno(errno)),
    };
    Ok(Await { child, status_at, usage_at, at_once: options & NO_HANG != 0, stops: options & UNTRACED != 0, continues: options & CONTINUED != 0, cloned_only: options & CLONED != 0 && options & ALL == 0, information: None })
}

/// `request` が sendfile なら、写す元の記述子。
///
/// # 契約
/// - 後: sendfile と sendfile64 の二つ目の引数、他は `None` @test(processes_behave_like_linux)
#[must_use]
pub(crate) const fn sent_from(abi: Abi, request: &Request) -> Option<i32> {
    match numbers::numbered(abi, request.number) {
        Some(Call::SendFile | Call::SendFile64) => {
            let [_, from, ..] = request.arguments;
            Some(low32(from).cast_signed())
        }
        Some(_) | None => None,
    }
}

/// レジスタへ戻す答え。
///
/// # 契約
/// - 後: 成功なら値、失敗なら errno の負の数 @test(sake-linux calls::tests::errors_come_back_as_negative_numbers)
fn answer(result: Result<u64, Errno>) -> u64 {
    match result {
        Ok(value) => value,
        Err(error) => u64::from(error.number()).wrapping_neg(),
    }
}

/// 16 ビットの識別。収まらない値は 65534 (overflowuid) になる。
///
/// # 契約
/// - 後: 16 ビットに収まれば同じ値、収まらなければ 65534 @test(sake-linux calls::tests::wide_identities_overflow_in_the_old_calls)
#[flux_rs::spec(fn(u32) -> u32{v: v <= 65535})]
const fn narrow(id: u32) -> u32 {
    if id <= 0xFFFF { id } else { 65534 }
}

/// 16 ビットの識別の引数。上の半分は見ない。
///
/// # 契約
/// - 後: 下の 16 ビット。それが -1 なら 32 ビットの -1 @test(sake-linux calls::tests::wide_identities_overflow_in_the_old_calls)
const fn widen(id: u32) -> u32 {
    let low = id & 0xFFFF;
    if low == 0xFFFF { u32::MAX } else { low }
}

/// ゲストの番地。
type Address = u64;
/// 読み書きするゲストの範囲 (先頭と長さ)。
type Piece = (u64, u64);

/// 一度に読み書きする長さ。
///
/// # 契約
/// - 後: `len` と、一度に読み書きできる上限の、小さい方 @test(sake-linux calls::tests::transfers_are_cut_at_the_limit)
fn transfer(len: u64) -> usize {
    host_len(low32(len.min(u64::from(TRANSFER_LIMIT))))
}

/// 中断した呼び出しの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Interruption {
    /// 動作が `SA_RESTART` ならやり直し、他は EINTR。
    Restartable,
    /// この値を答える。
    Answer(u64),
}

/// システムコールが使うもの。
pub(crate) struct Service<'a, R, H, I, S> {
    /// 実行ファイルの種類。
    pub abi: Abi,
    /// ゲストのメモリ。
    pub memory: ProcessMemory<'a, R>,
    /// ホスト。
    pub host: &'a mut H,
    /// 標準入力。
    pub input: &'a mut I,
    /// ファイル。
    pub disk: &'a mut Disk<S>,
    /// スレッドの番号。
    pub number: u32,
    /// スレッドが自分について持つもの。
    pub thread: &'a mut Thread,
    /// シグナルの設定。
    /// プロセスのシグナルの動作。
    pub process: &'a mut ProcessState,
    pub signals: &'a mut Signals,
    /// 待っていた呼び出しを続けるときの、待った理由。始めての呼び出しは `None`。
    pub resumed: Option<Waits>,
    /// 呼んだプロセスのアドレス空間。
    pub space: ProcessId,
    /// 全てのプロセスの futex の待ちの列。
    pub futexes: &'a mut Futexes,
    /// 終わっていないプロセスが他にあるか。無ければ、時刻と入力はホストで直に待つ。
    pub others: bool,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `request` のシステムコールを処理する。
    ///
    /// # 契約
    /// - 拒む: 実装していない番号と扱わない使い方は `Unsupported`、ホストか kome の失敗なら `End`
    /// - 後: 終わるシステムコールなら終了コード、他はレジスタへ戻す答え @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self.disk, self.host, self.input, self.memory, self.signals, self.thread — 処理の途中で止まる @test(sake-linux::run unknown_calls_stop_with_their_number)
    pub(crate) fn call(&mut self, request: &Request) -> Result<Outcome, End> {
        let number = request.number;
        let Some(call) = numbers::numbered(self.abi, number) else {
            return if number > LAST_CALL { Ok(Outcome::Answer(answer(Err(Errno::NoCall)))) } else { Err(End::Unsupported(Unsupported::Call(number))) };
        };
        settle(number, self.perform(call, request))
    }

    /// 待っていた `request` を、シグナルが中断する。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 眠りは残りの時間を書き、poll は起きたことを空にして EINTR。写し終えた分がある呼び出しはその長さ。他はやり直せる @test(handlers_run_like_linux)
    pub(crate) fn interrupted(&mut self, request: &Request) -> Result<Interruption, End> {
        let [first, second, third, fourth, ..] = request.arguments;
        let interrupted = Interruption::Answer(answer(Err(Errno::Interrupted)));
        let waits = self.resumed.absent(Absent::Unset, Waits { case: Case::EndlessSignal, done: 0, until: None, input: false, opened: None });
        let left = waits.until.map(|until| until.nanos().saturating_sub(self.host.now().nanos())).absent(Absent::Omitted, 0);
        let pair = [left / SECOND, left % SECOND];
        let rest = if waits.done > 0 { Interruption::Answer(waits.done) } else { Interruption::Restartable };
        // (相手を待っていた `open` は、記述子を閉じて、何も開かなかったことにする)
        if let Some(fd) = waits.opened {
            self.disk.files.close(fd).map_err(crate::run::broken)?;
        }
        let Some(call) = numbers::numbered(self.abi, request.number) else { return Ok(rest) };
        // (待ちの列から抜ける。期限を付けた待ちは、やり直さない)
        if matches!(call, Call::Futex(_)) {
            self.futexes.waiters.leave(self.number);
            return Ok(if waits.until.is_some() { interrupted } else { rest });
        }
        // (残りの時間は、長さで待つ呼び出しだけが書く。書けない番地でも、答えは同じ)
        if matches!(call, Call::Sleep) {
            self.remaining(second, self.abi.encode(&pair))?;
        } else if matches!(call, Call::SleepClock | Call::SleepClock64) {
            if low32(second) & sleep::UNTIL == 0 {
                let wide = matches!(call, Call::SleepClock64);
                let bytes = if wide { Abi::Arm64.encode(&pair) } else { self.abi.encode(&pair) };
                self.remaining(fourth, bytes)?;
            }
        } else if matches!(call, Call::Poll | Call::PollFor) {
            self.forget_events(first, low32(second))?;
            if matches!(call, Call::PollFor) && waits.until.is_some() {
                self.memory.copy_out(third, &Abi::Arm64.encode(&pair))?;
            }
        } else if !matches!(call, Call::SignalSuspend | Call::OldSignalSuspend | Call::Pause | Call::EpollWait | Call::EpollPwait) {
            return Ok(rest);
        }
        Ok(interrupted)
    }

    /// 残りの時間の並び `bytes` を `at` へ書く (`at` が 0 なら書かない)。
    fn remaining(&mut self, at: u64, bytes: Vec<u8>) -> Result<(), End> {
        if at != 0 {
            self.memory.copy_out(at, &bytes)?;
        }
        Ok(())
    }

    /// clone3(2)。引数は `at` の `size` バイトの `struct clone_args`。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT、他は [`clone::arguments`] の通り
    /// - 後: 欄の頼み @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    fn clone_with(&mut self, at: u64, size: u64) -> Result<Spawn, Failure> {
        let mut text = vec![0; clone::readable(size)?];
        if !self.abi.reaches(at, size) || self.memory.copy_in(at, &mut text)? < text.len() {
            return Err(Errno::BadAddress.into());
        }
        let read = clone::arguments(&text, self.identity().user == 0).map_err(unmade)?;
        Ok(spawned(read.cloning, read.stack, read.parent_id_at, read.child_id_at, read.tls))
    }

    /// 呼んだスレッドの識別。
    pub(crate) const fn identity(&self) -> Identity {
        self.process.identity(self.thread)
    }

    /// システムコール `call` を行う。
    ///
    /// # 契約
    /// - 拒む: Linux が断れば errno、扱わない使い方なら `Unsupported`、ホストか kome の失敗なら `End`
    /// - 後: 終わるシステムコールなら終了コード、他は成功の答え @test(sort_orders_like_linux)
    fn perform(&mut self, call: Call, request: &Request) -> Result<Outcome, Failure> {
        // 番地・長さ・位置は 64 ビットのまま、C の int・unsigned int の引数は下の 32 ビットだけを見る。
        let [first, second, third, fourth, fifth, sixth] = request.arguments;
        let [first32, second32, third32, fourth32, fifth32, sixth32] = request.arguments.map(low32);
        // (内容を減らしうる呼び出しの前に、置いてある量を最大に数える)
        if matches!(call, Call::Break | Call::Map | Call::MapBytes | Call::Unmap | Call::Execute | Call::ExecuteAt) {
            self.observe()?;
        }
        match call {
            Call::Exit => {
                let [code, ..] = first32.to_le_bytes();
                return Ok(Outcome::Left(code));
            }
            Call::ExitGroup => {
                let [code, ..] = first32.to_le_bytes();
                return Ok(Outcome::Exit(code));
            }
            Call::System => return Ok(Outcome::System(first)),
            Call::Priority => return Ok(Outcome::Schedule(SchedulerCall::Priority { which: first32, who: second32 })),
            Call::SetPriority => return Ok(Outcome::Schedule(SchedulerCall::SetPriority { which: first32, who: second32, value: third32.cast_signed() })),
            Call::Affinity => return Ok(Outcome::Schedule(SchedulerCall::Affinity { process: first32, length: second32, at: third })),
            Call::SetAffinity => return Ok(Outcome::Schedule(SchedulerCall::SetAffinity { process: first32, length: second32, at: third })),
            Call::Yield => return Ok(Outcome::Schedule(SchedulerCall::Yield)),
            Call::Fork => return Ok(Outcome::Spawn(Spawn::forking(Sharing::Copy))),
            Call::VirtualFork => return Ok(Outcome::Spawn(Spawn::forking(Sharing::Borrow))),
            Call::Clone => return clone::combined(first32).map(|cloning| Outcome::Spawn(spawned(cloning, second, third, fifth, fourth))).map_err(unmade),
            Call::CloneWith => return self.clone_with(first, second).map(Outcome::Spawn),
            Call::WaitPid => return await_child(first32, second, third32, 0).map(Outcome::Await),
            Call::Wait => return await_child(first32, second, third32, fourth).map(Outcome::Await),
            Call::WaitId => {
                let wanted = waiting::wanting(waiting::Asked { kind: first32, id: second32, options: fourth32 });
                return Ok(match wanted {
                    Ok(Wanting { child, at_once, exited, stops, continues, kept, cloned_only }) => {
                        let information = Some(Information { at: third, exited, kept });
                        Outcome::Await(Await { child, status_at: 0, usage_at: fifth, at_once, stops, continues, cloned_only, information })
                    }
                    Err(errno) => Outcome::Refusing { errno, at: third },
                });
            }
            Call::Read => {
                if let Some(read) = self.told_read(first32, second, third) {
                    return Ok(Outcome::Told(read));
                }
                self.read(first32, &[(second, third)])
            }
            Call::ReadVector => self.read_vector(first32, second, third),
            Call::Write => self.write(first32, &[(second, third)]),
            Call::WriteVector => self.write_vector(first32, second, third),
            Call::Break => self.memory.set_break(first).map_err(Failure::End),
            Call::Map => self.map_memory(FileMap { at: first, len: second, bits: third32, flags: fourth32, descriptor: fifth32, offset: sixth.saturating_mul(u64::from(sake_mem::guest::PAGE)) }),
            Call::MapBytes => {
                if page_down(sixth) == sixth { self.map_memory(FileMap { at: first, len: second, bits: third32, flags: fourth32, descriptor: fifth32, offset: sixth }) } else { Err(Errno::Invalid.into()) }
            }
            Call::Unmap => self.memory.unmap(first, second),
            Call::Protect => self.memory.protect(first, second, third),
            Call::MemoryAdvise => self.memory.advise_memory(first, second, third32),
            Call::MemorySync => self.memory.sync_memory(first, second, third32),
            Call::Remap => self.memory.remap(Asked { old: Stretch { at: first, length: second }, length: third, flags: fourth, to: fifth }),
            Call::Name => self.name(first),
            Call::Personality => self.personality(first32),
            // (64 ビットでは、長さは三つ目の引数そのもの)
            Call::Advise if self.abi.word() == 8 => self.advise(first32.cast_signed(), third.cast_signed(), fourth32),
            Call::Advise => self.advise(first32.cast_signed(), fourth.cast_signed(), fifth32),
            Call::AdviseWide => self.advise(first32.cast_signed(), self.abi.position([fourth, fifth]), sixth32),
            Call::CopyRange => self.copy_range([first, second, third, fourth], fifth, sixth32),
            Call::SetAttribute => self.attributes(Extended::Set, Subject::Followed(first), [second, third, fourth, fifth]),
            Call::SetLinkAttribute => self.attributes(Extended::Set, Subject::Link(first), [second, third, fourth, fifth]),
            Call::SetOpenAttribute => self.attributes(Extended::Set, Subject::Open(first32.cast_signed()), [second, third, fourth, fifth]),
            Call::Attribute => self.attributes(Extended::Get, Subject::Followed(first), [second, third, fourth, fifth]),
            Call::LinkAttribute => self.attributes(Extended::Get, Subject::Link(first), [second, third, fourth, fifth]),
            Call::OpenAttribute => self.attributes(Extended::Get, Subject::Open(first32.cast_signed()), [second, third, fourth, fifth]),
            Call::Attributes => self.attributes(Extended::List, Subject::Followed(first), [second, third, fourth, fifth]),
            Call::LinkAttributes => self.attributes(Extended::List, Subject::Link(first), [second, third, fourth, fifth]),
            Call::OpenAttributes => self.attributes(Extended::List, Subject::Open(first32.cast_signed()), [second, third, fourth, fifth]),
            Call::RemoveAttribute => self.attributes(Extended::Remove, Subject::Followed(first), [second, third, fourth, fifth]),
            Call::RemoveLinkAttribute => self.attributes(Extended::Remove, Subject::Link(first), [second, third, fourth, fifth]),
            Call::RemoveOpenAttribute => self.attributes(Extended::Remove, Subject::Open(first32.cast_signed()), [second, third, fourth, fifth]),
            Call::Process => Ok(self.identity().process.into()),
            Call::ThreadNumber => Ok(self.number.into()),
            // set_tid_address の答えもスレッドの番号。覚えた番地には、このメモリを手放すときに 0 を書く。
            Call::ThreadAddress => {
                self.thread.clear_at(first);
                Ok(self.number.into())
            }
            Call::Parent => Ok(self.identity().parent.into()),
            Call::User16 => Ok(narrow(self.identity().user).into()),
            Call::Group16 => Ok(narrow(self.identity().group).into()),
            Call::User => Ok(self.identity().user.into()),
            Call::Group => Ok(self.identity().group.into()),
            Call::UserTriple16 => {
                let [low, high, ..] = narrow(self.identity().user).to_le_bytes();
                self.triple([first, second, third], &[low, high])
            }
            Call::GroupTriple16 => {
                let [low, high, ..] = narrow(self.identity().group).to_le_bytes();
                self.triple([first, second, third], &[low, high])
            }
            Call::UserTriple => self.triple([first, second, third], &self.identity().user.to_le_bytes()),
            Call::GroupTriple => self.triple([first, second, third], &self.identity().group.to_le_bytes()),
            Call::RobustList => robust::head(self.abi.longs(), second).map(|()| {
                self.thread.guard(first);
                0
            }).map_err(Failure::from),
            Call::Control => self.device_control(first32, second32, third),
            Call::Poll => self.poll(first, second32, third32),
            Call::EpollCreate => self.epoll_create(first32.cast_signed()),
            Call::EpollOpen => self.epoll_open(first32),
            Call::EpollControl => self.epoll_control(epoll::Controlled { watch: Watch { epoll: first32.cast_signed(), fd: third32.cast_signed() }, operation: second32, event: fourth }),
            Call::EpollWait => self.epoll_wait(first32.cast_signed(), [second, 0, 0], third, fourth32),
            Call::EpollPwait => self.epoll_wait(first32.cast_signed(), [second, fifth, sixth], third, fourth32),
            Call::PollFor => self.poll_for(first, second32, third, fourth, fifth),
            Call::SignalAction => self.signal_action(first32, second, third, fourth),
            Call::SignalMask => self.signal_mask(first32, second, third, fourth),
            Call::SignalStack => self.signal_stack(request.pointer, first, second),
            Call::SignalSuspend => self.signal_suspend(first, second),
            Call::OldSignalSuspend => Err(self.suspend_until_signal(u64::from(third32))),
            Call::Pause => Err(self.suspend_until_signal(self.signals.blocked())),
            Call::SignalPending => self.signal_pending(first, second),
            Call::Usage => self.usage(first32, second),
            Call::Times => self.times(first),
            Call::Privileged(wanted) => self.privileged(wanted, request),
            Call::Kill => return Ok(kill(first32, second32)),
            Call::GroupOf => return Ok(Outcome::Jobs(JobCall::Group(first32))),
            Call::OwnGroup => return Ok(Outcome::Jobs(JobCall::Group(0))),
            Call::JoinGroup => return Ok(Outcome::Jobs(JobCall::Join { process: first32, group: second32 })),
            Call::SessionOf => return Ok(Outcome::Jobs(JobCall::Session(first32))),
            Call::NewSession => return Ok(Outcome::Jobs(JobCall::Lead)),
            Call::ThreadKill => return thread_kill(None, first32, second32),
            Call::ThreadGroupKill => return thread_kill(Some(first32), second32, third32),
            Call::SetUser16 => self.thread.set_user(widen(first32)).map_err(Failure::from),
            Call::SetGroup16 => self.thread.set_group(widen(first32)).map_err(Failure::from),
            Call::SetUser => self.thread.set_user(first32).map_err(Failure::from),
            Call::SetGroup => self.thread.set_group(first32).map_err(Failure::from),
            Call::Random => self.random(first, second, third32),
            Call::OldLimit => self.limit(first32, second, i32::MAX.cast_unsigned().into()),
            Call::Limit => self.limit(first32, second, self.abi.width().last().get()),
            Call::Limits => self.limits(first32, second32, third, fourth),
            Call::ProcessControl => self.process_control(first32, second),
            Call::Restartable => return self.restartable(first, second32, third32, fourth32),
            Call::SendFile => self.send_file(first32, second32, third, fourth, false),
            Call::SendFile64 => self.send_file(first32, second32, third, fourth, true),
            Call::Seconds => self.seconds(first),
            Call::TimeOfDay => self.time_of_day(first, second),
            Call::Clock => self.clock(first32, second, Shape::Long),
            Call::Clock64 => self.clock(first32, second, Shape::Wide),
            Call::Resolution => self.clock_resolution(first32, second, Shape::Long),
            Call::Resolution64 => self.clock_resolution(first32, second, Shape::Wide),
            Call::Alarm => Ok(self.alarm(first32)),
            Call::GetTimer => self.get_timer(first32, second),
            Call::SetTimer => self.set_timer(first32, second, third),
            Call::Sleep => self.sleep(1, 0, first, Shape::Long),
            Call::SleepClock => self.sleep(first32, second32, third, Shape::Long),
            Call::SleepClock64 => self.sleep(first32, second32, third, Shape::Wide),
            Call::Groups => if first32.cast_signed() < 0 { Err(Errno::Invalid.into()) } else { Ok(0) },
            Call::Sync => Ok(0),
            Call::Futex(shape) => self.futex(first, second32, third32, fourth, low32(sixth), shape),
            // (`/proc/sys/kernel/dmesg_restrict` は 1: 特権の無い利用者には、何も許さない)
            Call::Log => Err(Errno::NotPermitted.into()),
            Call::Execute => return self.execute(files::AT_CURRENT, first, second, third, 0),
            Call::ExecuteAt => return self.execute(first32, second, third, fourth, fifth32),
            Call::File(call) => self.file(call, [first, second, third, fourth, fifth, sixth]),
        }.map(Outcome::Answer)
    }

    /// 待つ前に写し終えた長さ。
    fn done(&self) -> u64 {
        self.resumed.map(|waits| waits.done).absent(Absent::Unset, 0)
    }

    /// 呼び出しの終わる時刻。始めての呼び出しなら今から `limit` の後 (無ければ、時計の終わりを越えれば `None`)。
    ///
    /// # 契約
    /// - 後: 続ける呼び出しは、始めに決めた時刻 @test(processes_behave_like_linux)
    fn deadline(&mut self, limit: Option<u64>) -> Option<Instant> {
        match self.resumed {
            Some(waits) => waits.until,
            None => limit.and_then(|nanos| self.host.now().nanos().checked_add(nanos)).map(Instant::from_nanos),
        }
    }

    /// 範囲の全てが利用者の番地に収まることを、写す前に確かめる。
    ///
    /// # 契約
    /// - 拒む: 終わりを越える範囲があれば EFAULT
    /// - 後: `pieces` のどれも利用者の番地に収まる @test(sake-linux::arm64 arm64::programs_end_like_linux)
    fn reach(&self, pieces: &[Piece]) -> Result<(), Errno> {
        if pieces.iter().all(|(start, len)| self.abi.reaches(*start, *len)) { Ok(()) } else { Err(Errno::BadAddress) }
    }

    /// personality(2)。
    ///
    /// # 契約
    /// - 拒む: uname の答えや番地の割り当てを変える旗は扱わない使い方
    /// - 後: 呼ぶ前の旗。尋ねる値でなければ、旗は `asked` @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u64, Failure>)]
    fn personality(&mut self, asked: u32) -> Result<u64, Failure> {
        let before = self.thread.persona;
        self.thread.persona = before.asked(asked).ok_or(Failure::Unsupported(Case::Personality))?;
        Ok(before.value().into())
    }

    /// uname(2)。機械の名前は AT_PLATFORM と同じ (i386 では `setarch i386` と同じく i686)。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: `at` に、65 バイトずつの六つの名前 (OS・機械の名前・版・組み立ての版・CPU・領域) @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<u64, Failure>)]
    fn name(&mut self, at: u64) -> Result<u64, Failure> {
        let mut names = Vec::with_capacity(UTS_FIELD.saturating_mul(6));
        for name in [SYSTEM_NAME, NODE_NAME, RELEASE, BUILD, self.abi.platform(), DOMAIN_NAME] {
            let end = names.len().saturating_add(UTS_FIELD);
            names.extend_from_slice(name.to_bytes());
            names.resize(end, 0);
        }
        if self.memory.copy_out(at, &names)? < names.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }
}

/// システムコール `number` の結果を、命令へ戻す形にする。
///
/// # 契約
/// - 拒む: 扱わない使い方なら `Unsupported::Use`、ホストか kome の失敗なら `End`
/// - 後: 失敗なら errno の負の数の答え、シグナルを送ったならその終わり、他は `result` @test(sake-linux calls::tests::errors_come_back_as_negative_numbers)
pub(crate) fn settle(number: u32, result: Result<Outcome, Failure>) -> Result<Outcome, End> {
    match result {
        Ok(outcome) => Ok(outcome),
        Err(Failure::Errno(error)) => Ok(Outcome::Answer(answer(Err(error)))),
        Err(Failure::Unsupported(case)) => Err(End::Unsupported(Unsupported::Use { call: number, case })),
        Err(Failure::End(end)) => Err(end),
        Err(Failure::Killed(signal)) => Ok(Outcome::Killed(signal)),
        Err(Failure::Waits(waits)) => Ok(Outcome::Block(waits)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_come_back_as_negative_numbers() {
        // 本物の Linux の番号 (asm-generic/errno-base.h・errno.h)。
        let numbers = [(Errno::NotPermitted, 1), (Errno::NoProcess, 3), (Errno::BadDescriptor, 9), (Errno::NoMemory, 12), (Errno::Access, 13), (Errno::BadAddress, 14), (Errno::Busy, 16), (Errno::Exists, 17), (Errno::NoDevice, 19), (Errno::Invalid, 22), (Errno::NotTerminal, 25), (Errno::NotSeekable, 29), (Errno::NoCall, 38), (Errno::NoEntry, 2), (Errno::Io, 5), (Errno::NothingThere, 6), (Errno::Again, 11), (Errno::NotDirectory, 20), (Errno::IsDirectory, 21), (Errno::TooManyOpen, 24), (Errno::TooLarge, 27), (Errno::NoSpace, 28), (Errno::NoReader, 32), (Errno::Range, 34), (Errno::TooLong, 36), (Errno::NotEmpty, 39), (Errno::TooManyLinks, 40), (Errno::Overflow, 75)];
        for (error, number) in numbers {
            assert_eq!(answer(Err(error)), 0u64.wrapping_sub(number));
        }
        assert_eq!(answer(Ok(5)), 5);
    }

    #[test]
    fn transfers_are_cut_at_the_limit() {
        assert_eq!([0, 5, 0x7FFF_EFFF, 0x7FFF_F000, 0x1_0000_0001, u64::MAX].map(transfer), [0, 5, 0x7FFF_EFFF, 0x7FFF_F000, 0x7FFF_F000, 0x7FFF_F000]);
    }

    #[test]
    fn wide_identities_overflow_in_the_old_calls() {
        assert_eq!([0, 1000, 0xFFFF, 0x1_0000, u32::MAX].map(narrow), [0, 1000, 0xFFFF, 65534, 65534]);
        assert_eq!([0, 1000, 0xFFFF, 0x1_0000, 0x2_0005, u32::MAX].map(widen), [0, 1000, u32::MAX, 0, 5, u32::MAX]);
    }
}
