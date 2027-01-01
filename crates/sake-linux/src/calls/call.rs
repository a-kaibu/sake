//! ゲストの呼んだシステムコールの形。

use super::*;
use super::uring::RingCall;
use sake_linux_core::select::Timeout;

mod schedule;
pub use self::schedule::SchedulerCall;

/// 実装しているシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// exit。呼んだスレッドだけが終わる。
    Exit,
    /// exit_group。
    ExitGroup,
    /// mbind・get_mempolicy・set_mempolicy。NUMA を持たない作りのカーネルには無く、ENOSYS。
    MemoryPolicy,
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
    /// setrlimit。
    SetLimit,
    /// ppoll と ppoll_time64。値は待つ時間の形。
    PollFor(Shape),
    /// `_newselect` と `pselect6`。値は待つ時間の形。
    Select(Timeout),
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
    /// adjtimex。
    AdjustTime(sake_linux_core::adjtime::Layout),
    /// clock_adjtime。
    AdjustClock(sake_linux_core::adjtime::Layout),
    /// System V の伝文の列の呼び出し。
    Message(crate::calls::MessageCall),
    /// System V のセマフォの呼び出し。
    Semaphore(crate::calls::SemaphoreCall),
    /// inotify の呼び出し。
    Notify(NotifyCall),
    /// io_uring。
    Ring(RingCall),
    /// System V の共有メモリの呼び出し。
    Segment(crate::calls::SegmentCall),
    /// ioprio_get。
    IoPriority,
    /// ioprio_set。
    SetIoPriority,
    /// sched_getaffinity。
    Affinity,
    /// sched_setaffinity。
    SetAffinity,
    /// sched_getattr。
    SchedulingAttributes,
    /// sched_setattr。
    SetSchedulingAttributes,
    /// sched_getscheduler などの決め方と優先度の呼び出し。
    Scheduling(sake_linux_core::sched_policy::Query),
    /// ptrace。
    Trace,
    /// process_vm_readv。
    PeerRead,
    /// process_vm_writev。
    PeerWrite,
    /// kill。
    Kill,
    /// getcpu。
    CurrentProcessor,
    /// pidfd_open。
    ProcessDescriptor,
    /// pidfd_send_signal。
    SignalDescriptor,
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
    /// seccomp。
    Seccomp,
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
    /// mlock。
    LockMemory,
    /// mlock2。
    LockMemoryWith,
    /// munlock。
    UnlockMemory,
    /// munlockall。
    UnlockAllMemory,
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
    /// タイマー。
    Timers(timer::TimerCall),
    /// nanosleep。
    Sleep,
    /// clock_nanosleep (時刻の欄は `long`)。
    SleepClock,
    /// i386 の clock_nanosleep_time64。
    SleepClock64,
    /// getgroups (属する他のグループは無い)。
    Groups,
    /// setgroups。特権の無い利用者には、作った名前空間の中でも断る。
    SetGroups,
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
    /// seccomp の濾過の見る命令の番地 (呼び出しの次の命令。vsyscall はその入口)。
    pub counter: u64,
}
