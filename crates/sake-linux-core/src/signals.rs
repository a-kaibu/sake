//! シグナルの設定: シグナルごとの動作 (rt_sigaction)、止めているシグナル (rt_sigprocmask)、別のスタック (sigaltstack)。

mod thread;
mod delivery;
mod process;
mod cause;
mod timers;
pub mod descriptor;

pub mod frame64;
pub mod frame_a64;
pub mod siginfo;

pub use self::cause::Cause;

use sake_num::{Absent, OrAbsent as _};

use crate::errno::Errno;
use crate::signal::{DefaultAction, Signal};

/// シグナルの数 (番号は 1 から)。
const COUNT: usize = 64;
/// 止めることも動作を替えることもできないシグナル (SIGKILL と SIGSTOP) のビット。
const KERNEL_ONLY: u64 = 1 << 8 | 1 << 18;
/// 既定の動作 (SIG_DFL)。
const DEFAULT: u64 = 0;
/// 無視 (SIG_IGN)。
const IGNORE: u64 = 1;
/// 終わった子を残さない旗 (SA_NOCLDWAIT)。
const NO_CHILD_WAIT: u64 = 2;
/// カーネルが覚える動作の旗 (UAPI_SA_FLAGS)。他の旗は消える。
const ACTION_FLAGS: u64 = 0xDC00_0807;
/// 子が止まるか続くときに SIGCHLD を送らない旗 (SA_NOCLDSTOP)。
const NO_STOP_NOTICE: u64 = 1;
/// 別のスタックの旗: その上で動いている (SS_ONSTACK)。
const ON_STACK: u32 = 1;
/// 別のスタックの旗: 使わない (SS_DISABLE)。
const DISABLED: u32 = 2;
/// 別のスタックの旗: 配るときに外す (SS_AUTODISARM)。
const AUTO_DISARM: u32 = 1 << 31;
/// 別のスタックへ移って処理する旗 (SA_ONSTACK)。
const ALTERNATE: u64 = 0x0800_0000;
/// siginfo と ucontext を渡す旗 (SA_SIGINFO)。
const DETAILED: u64 = 4;
/// 戻る関数を持つ旗 (SA_RESTORER)。
const RESTORER: u64 = 0x0400_0000;
/// 中断した呼び出しをやり直す旗 (SA_RESTART)。
const RESTARTS: u64 = 0x1000_0000;
/// 処理の間に同じシグナルを止めない旗 (SA_NODEFER)。
const NOT_DEFERRED: u64 = 0x4000_0000;
/// 配るときに動作を既定へ戻す旗 (SA_RESETHAND)。
const ONCE: u64 = 0x8000_0000;

/// ゲストの関数へ配るシグナル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caught {
    /// 番号。
    pub number: u8,
    /// 処理する関数。
    pub handler: u64,
    /// 戻る関数 (`SA_RESTORER` の無い動作は `None`)。
    pub restorer: Option<u64>,
    /// siginfo と ucontext を渡すか。
    pub detailed: bool,
    /// 別のスタックへ移るか。
    pub alternate: bool,
    /// 配る前に止めていたシグナル。
    pub blocked: u64,
    /// 配る前の別のスタック。
    pub stack: AltStack,
    /// 処理の間に足して止めるシグナル。
    during: u64,
}

/// 一つのシグナルの動作 (kernel_sigaction)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Action {
    /// 処理する関数か、既定 (0)・無視 (1)。
    pub handler: u64,
    /// 旗。
    pub flags: u64,
    /// 処理から戻る関数。
    pub restorer: u64,
    /// 処理の間に止めるシグナル。
    pub mask: u64,
}

/// 別のスタックを替えるスレッドの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    /// スタックポインタ。
    pub pointer: u64,
    /// 別のスタックの大きさの下限 (MINSIGSTKSZ)。
    pub smallest: u64,
}

/// 別のスタック (stack_t)。大きさ 0 は、使わない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AltStack {
    /// 先頭。
    pub start: u64,
    /// 旗。
    pub flags: u32,
    /// バイト数。
    pub size: u64,
}

impl AltStack {
    /// 末尾の次の番地。
    #[must_use]
    pub const fn end(self) -> u64 {
        self.start.wrapping_add(self.size)
    }

    /// 使うスタックがあるか。
    #[must_use]
    pub const fn enabled(self) -> bool {
        self.size != 0
    }

    /// `SA_ONSTACK` の指定 `alternate` の動作を `pointer` から配るとき、このスタックの末尾へ移るか。
    ///
    /// # 契約
    /// - 後: 指定があり、使うスタックがあって、`pointer` がその上に無いときだけ `true` @test(an_alternate_stack_is_entered_only_from_outside)
    #[must_use]
    pub const fn enters(self, alternate: bool, pointer: u64) -> bool {
        alternate && self.enabled() && !self.holds(pointer)
    }

    /// `pointer` が先頭より上でバイト数以内にあるか。
    #[must_use]
    pub const fn covers(self, pointer: u64) -> bool {
        pointer > self.start && pointer.wrapping_sub(self.start) <= self.size
    }

    /// スタックポインタ `pointer` がこのスタックの上にあるか。
    ///
    /// # 契約
    /// - 後: 配るときに外す旗が無く、`pointer` が先頭より上でバイト数以内なら `true` @test(signal_calls_match_linux)
    #[must_use]
    pub const fn holds(self, pointer: u64) -> bool {
        self.flags & AUTO_DISARM == 0 && self.covers(pointer)
    }
}

/// `words` の 8 バイトの並び。
fn words(words: &[u64]) -> impl Iterator<Item = u8> {
    words.iter().flat_map(|word| word.to_le_bytes())
}

/// 止めているシグナルの替え方 (rt_sigprocmask の how)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 足す。
    Block,
    /// 外す。
    Unblock,
    /// 置き換える。
    Replace,
}

impl Change {
    /// 番号 `how` の替え方。
    ///
    /// # 契約
    /// - 拒む: 0 から 2 の他なら EINVAL
    /// - 後: 0 は足す、1 は外す、2 は置き換える @test(signal_calls_match_linux)
    pub const fn numbered(how: u32) -> Result<Change, Errno> {
        match how {
            0 => Ok(Change::Block),
            1 => Ok(Change::Unblock),
            2 => Ok(Change::Replace),
            _ => Err(Errno::Invalid),
        }
    }
}

/// 命令の失敗のシグナルが、プロセスに何をするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// 終わらせる。
    Ends,
    /// ゲストの関数が処理する。
    Handled,
}

/// シグナルを残す列。Linux はスレッドの列とプロセスの列を別に持ち、同じシグナルを一つずつ残して、スレッドの列を先に配る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Queue {
    /// スレッドを指して送ったもの (tkill・tgkill と SIGPIPE)。
    Thread,
    /// プロセスへ送ったもの (kill と SIGCHLD)。
    Process,
}

/// 残っているシグナル一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Waiting {
    signal: Signal,
    cause: Cause,
}

impl Waiting {
    /// 一つの列の中で配る順の鍵。
    const fn order(&self) -> (bool, Signal) {
        (SYNCHRONOUS & self.signal.bit() == 0, self.signal)
    }
}

/// 送ったシグナルが、プロセスに何をするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    /// 終わらせる。
    Ends,
    /// 無視して捨てたか、配るまで残る。
    Passed,
    /// 実時間シグナルの待ち行列が一杯で、足せなかった。
    Full,
}

/// 配る時になった、残っていたシグナル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// 終わらせる。
    Ends(Signal),
    /// ゲストの関数へ配る。
    Catch(Signal, Cause),
    /// 追われているので、動作を行う前に追う側へ知らせる。
    Reports(Signal, Cause),
    /// 止める。
    Stops(Signal),
    /// 追われているスレッドが、このシグナルのグループの停止に加わる。
    Traps(Signal),
}

/// 命令の失敗のシグナル。残っている中で最初に配る。
const SYNCHRONOUS: u64 = Signal::SEGMENTATION.bit() | Signal::BUS.bit() | Signal::ILLEGAL_INSTRUCTION.bit() | Signal::TRAP.bit() | Signal::FLOATING_POINT.bit() | Signal::SYSTEM_CALL.bit();
/// 止めるシグナルと続けるシグナルは、送ると互いに残っているものを捨てる。
const STOPPING: u64 = 0b1111 << 18;
/// 待たせておける実時間シグナルの数 (RLIMIT_SIGPENDING)。
pub const PENDING_LIMIT: usize = 16_384;

/// 動作を替えた結果。
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Replaced {
    /// 前の動作。
    pub old: Action,
    /// 無視することになったシグナル。残っていれば [`Signals::discard`] で捨てる。
    pub ignored: Option<Signal>,
}

/// プロセスのシグナルの動作と、プロセスへ送られて残っているシグナル。同じプロセスのスレッドは、一つを分け合う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessSignals {
    /// 番号 1 からの動作。
    actions: [Action; COUNT],
    /// プロセスへ送られて (kill と SIGCHLD)、まだ配っていないシグナル (送った順)。実時間でないシグナルは一つずつ。
    pending: Vec<Waiting>,
    /// PID の名前空間の番号 1 で、既定の動作のシグナルを受けない (SIGNAL_UNKILLABLE)。
    unkillable: bool,
}

impl Default for ProcessSignals {
    /// 全て既定の動作で、残っているシグナルは無い。
    fn default() -> ProcessSignals {
        ProcessSignals { actions: [Action::default(); COUNT], pending: Vec::new(), unkillable: false }
    }
}

/// スレッドのシグナルの設定と、スレッドを指して送られたシグナル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signals {
    /// 止めているシグナル。番号 1 が最下位のビット。
    blocked: u64,
    /// 別のスタック。
    stack: AltStack,
    /// スレッドを指して送られて (tkill・tgkill と SIGPIPE)、まだ配っていないシグナル (送った順)。実時間でないシグナルは一つずつ。
    pending: Vec<Waiting>,
    /// 呼び出しの間だけ止めるシグナルを替えたときの、前の並び。
    saved: Option<u64>,
    /// プロセスの列のうち、長のスレッドに任せて、このスレッドは取らないもの。
    deferred: u64,
    /// 追われている (ptrace)。捨てるシグナルも残して、配る前に知らせる。
    traced: bool,
    /// 追われている間に始まったグループの停止の、まだ加わっていないもの。配るシグナルより先に止まる。
    trap: Option<Signal>,
}

impl Default for Signals {
    /// 何も止めず、別のスタックは無い。
    fn default() -> Signals {
        Signals { blocked: 0, stack: AltStack::default(), pending: Vec::new(), saved: None, deferred: 0, traced: false, trap: None }
    }
}

#[cfg(test)]
mod tests;
