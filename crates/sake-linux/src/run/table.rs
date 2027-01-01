//! プロセスの表: 番号ごとのプロセスの様子と、表を読むだけで決まる問い。

use sake_linux_core::userns::Global;
use sake_ordered::BTreeMap;

use kome::{ProcessId, ThreadId};

use crate::calls::{Await, Request};
use crate::end::End;
use crate::mman::Waits;
use crate::signals::Signals;
use crate::usage::{Account, Usage};
use crate::thread::{ProcessState, Thread};
use sake_linux_core::stat::Activity;

mod census;
mod members;
mod tracees;

/// 途中で待っているシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pending {
    pub(super) request: Request,
    pub(super) waits: Waits,
}

/// 置いた実行ファイルと、それを動かすスレッド。
pub(super) struct Placed<C> {
    pub(super) cpu: C,
    pub(super) process: ProcessId,
    pub(super) thread: ThreadId,
}

/// 一つのスレッドが、順番を待つ間も自分で持つもの。
pub(super) struct Strand<C> {
    pub(super) placed: Placed<C>,
    pub(super) own: Thread,
    pub(super) signals: Signals,
    pub(super) lease: Lease,
}

/// 順番の来ているスレッドと、そのプロセス。進める間は表から外れる。
pub(super) struct Task<C> {
    /// スレッドの番号。
    pub(super) thread: u32,
    pub(super) placed: Placed<C>,
    pub(super) own: Thread,
    /// プロセスが持つもの。
    pub(super) process: ProcessState,
    pub(super) signals: Signals,
    pub(super) lease: Lease,
}

/// 親を止めて作ったプロセスが、メモリを手放すときに親へ返すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lease {
    /// 待っている親は無い。
    Own,
    /// 番号 `parent` のスレッドが待っている。
    Waited { parent: u32 },
}

/// メモリを手放すスレッドから、手放すのに要るもの。
pub(super) struct Leaving<'a> {
    /// スレッドの番号。
    pub(super) thread: u32,
    /// プロセスの番号。
    pub(super) process: u32,
    /// メモリのアドレス空間。
    pub(super) space: ProcessId,
    /// kome のスレッド。
    pub(super) running: ThreadId,
    pub(super) own: &'a mut Thread,
    pub(super) lease: &'a mut Lease,
    /// プロセスの帳簿。
    pub(super) account: &'a mut Account,
}

impl<C> Strand<C> {
    /// このスレッド `thread` がメモリを手放すのに要るもの。
    pub(super) const fn leaving<'a>(&'a mut self, thread: u32, process: u32, account: &'a mut Account) -> Leaving<'a> {
        Leaving { thread, process, space: self.placed.process, running: self.placed.thread, own: &mut self.own, lease: &mut self.lease, account }
    }
}

/// `/proc` に出すのに読む、一つのスレッド。順番の来ているものも表にあるものも同じ形で読む。
pub(super) struct View<'a, C> {
    pub(super) process: &'a ProcessState,
    pub(super) own: &'a Thread,
    pub(super) signals: &'a Signals,
    pub(super) placed: &'a Placed<C>,
    /// プロセスのスレッドの数。
    pub(super) threads: u64,
}

impl<C> Task<C> {
    /// このスレッドの様子。`threads` はプロセスのスレッドの数。
    pub(super) const fn view(&self, threads: u64) -> View<'_, C> {
        View { process: &self.process, own: &self.own, signals: &self.signals, placed: &self.placed, threads }
    }

    /// このスレッドがメモリを手放すのに要るもの。
    pub(super) const fn leaving(&mut self) -> Leaving<'_> {
        Leaving { thread: self.thread, process: self.process.number(), space: self.placed.process, running: self.placed.thread, own: &mut self.own, lease: &mut self.lease, account: &mut self.process.account }
    }

    /// このスレッドとプロセスの帳簿に、使った量 `used` を足す。
    pub(super) fn spend(&mut self, used: Usage) {
        self.process.account.own = self.process.account.own.joined(used);
        self.own.used = self.own.used.joined(used);
    }
}

/// スレッドが止まっている理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Run {
    /// 順番が来れば進める。
    Ready,
    /// 子の終わりを待っている。
    Waiting(Await),
    /// 他のスレッドが進むまで、システムコールが終わらない。
    Blocked(Pending),
    /// 子がメモリを手放すのを待っている (vfork)。
    Suspended,
    /// 追う側を待って止まっている (ptrace)。
    Traced,
}

/// 表にある一つのスレッド。
pub(super) struct Entry<C> {
    pub(super) strand: Strand<C>,
    pub(super) run: Run,
}

impl<C> Entry<C> {
    /// スレッドが `threads` 個のプロセス `process` の、このスレッドの様子。
    pub(super) const fn view<'a>(&'a self, process: &'a ProcessState, threads: u64) -> View<'a, C> {
        View { process, own: &self.strand.own, signals: &self.strand.signals, placed: &self.strand.placed, threads }
    }

    /// `/proc/<番号>/stat` の進み具合。
    pub(super) const fn activity(&self) -> Activity {
        match self.run {
            Run::Ready => Activity::Running,
            Run::Waiting(_) | Run::Blocked(_) => Activity::Sleeping,
            Run::Suspended => Activity::Uninterruptible,
            Run::Traced => Activity::Traced,
        }
    }
}

/// 終わっていないプロセス。
pub(super) struct Process<C> {
    pub(super) state: ProcessState,
    /// 番号ごとのスレッド。
    pub(super) threads: BTreeMap<u32, Entry<C>>,
}

/// 終わって、親が受け取るのを待っているプロセス。
pub(super) struct Zombie {
    pub(super) own: Thread,
    pub(super) process: ProcessState,
    pub(super) signals: Signals,
    pub(super) end: End,
    /// 親でない追う側が、まだ受け取っていない (受け取るまで親には見せない)。
    pub(super) tracer: Option<u32>,
}

/// 終わったが、追う側がまだ受け取っていないスレッド (長でないもの)。
pub(super) struct Mourned {
    pub(super) tracer: u32,
    pub(super) thread: u32,
    pub(super) group: u32,
    pub(super) waited: Waited,
}

/// 表にあるスレッドと、そのプロセスを書き換える。
pub(super) struct Held<'a, C> {
    pub(super) state: &'a mut ProcessState,
    pub(super) entry: &'a mut Entry<C>,
}

/// 止まったか続いた子から受け取るもの。
#[derive(Clone, Copy)]
pub(super) struct Waited {
    /// `wait4` の書く、様子の語。
    pub(super) word: u32,
    /// `waitid` の `si_code` と `si_status`。
    pub(super) child: (u32, u32),
    pub(super) user: Global,
    pub(super) usage: Usage,
}

/// プロセスの番号ごとの様子。
pub(super) enum Slot<C> {
    Live(Box<Process<C>>),
    /// 順番の来ているスレッドが、プロセスの持つものと一緒に表の外にある。残りのスレッドはここに居る。
    Lent(BTreeMap<u32, Entry<C>>),
    Zombie(Box<Zombie>),
}

impl<C> Slot<C> {
    /// プロセスが持つもの。表の外にあれば `None`。
    pub(super) const fn state(&self) -> Option<&ProcessState> {
        match self {
            Slot::Live(process) => Some(&process.state),
            Slot::Zombie(zombie) => Some(&zombie.process),
            Slot::Lent(_) => None,
        }
    }

    /// プロセスが持つもの。表の外にあれば `None`。
    pub(super) const fn state_mut(&mut self) -> Option<&mut ProcessState> {
        match self {
            Slot::Live(process) => Some(&mut process.state),
            Slot::Zombie(zombie) => Some(&mut zombie.process),
            Slot::Lent(_) => None,
        }
    }

    /// 表にあるスレッド。
    const fn entries(&self) -> Option<&BTreeMap<u32, Entry<C>>> {
        match self {
            Slot::Live(process) => Some(&process.threads),
            Slot::Lent(threads) => Some(threads),
            Slot::Zombie(_) => None,
        }
    }
}

/// 番号 `pid` のプロセスの番号 `thread` のスレッドが、長の止めていないシグナルを長に任せる。長が子を待って止まっていれば任せない。
fn defer<C>(threads: &BTreeMap<u32, Entry<C>>, pid: u32, thread: u32, signals: &mut Signals) {
    let leader = match threads.get(&pid) {
        Some(leader) if thread != pid && leader.run != Run::Suspended => Some(&leader.strand.signals),
        Some(_) | None => None,
    };
    signals.defer(leader);
}

/// 利用者 `user` のスレッドなら、そのスレッドだけに残っているシグナルの数。
const fn private_of(own: &Thread, signals: &Signals, user: Global) -> usize {
    if own.user().number() == user.number() { signals.private() } else { 0 }
}

/// 利用者 `user` のスレッドなら、残っているシグナルの数。
const fn queued_of(own: &Thread, state: &ProcessState, signals: &Signals, user: Global) -> usize {
    if own.user().number() == user.number() { signals.queued(&state.handlers) } else { 0 }
}

/// プロセスの表。順番の来ているスレッドは、進める間は表から外れる。
pub(super) struct Table<C>(BTreeMap<u32, Slot<C>>);
