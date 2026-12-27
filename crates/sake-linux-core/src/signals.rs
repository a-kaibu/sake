//! シグナルの設定: シグナルごとの動作 (rt_sigaction)、止めているシグナル (rt_sigprocmask)、別のスタック (sigaltstack)。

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

/// シグナルの原因 (siginfo に書くもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// プロセスが送った (SI_USER)。
    Sent {
        /// 送ったプロセス。
        process: u32,
        /// 送った利用者。
        user: u32,
    },
    /// プロセスがスレッドを指して送った (SI_TKILL)。
    Directed {
        /// 送ったプロセス。
        process: u32,
        /// 送った利用者。
        user: u32,
    },
    /// カーネルが送った (SI_KERNEL。タイマーの SIGALRM)。
    Kernel,
    /// 子が終わった (SIGCHLD)。
    Child {
        /// si_code (CLD_EXITED か CLD_KILLED)。
        code: u32,
        /// 子のプロセス。
        process: u32,
        /// 子の利用者。
        user: u32,
        /// 終了コードか、終わらせたシグナルの番号。
        status: u32,
        /// 子が利用者の命令に使った時間 (clock_t の刻み)。
        ticks: u32,
    },
    /// 命令の失敗。
    Fault {
        /// si_code。
        code: u32,
        /// si_addr。
        address: u64,
    },
}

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
    /// 止める。
    Stops(Signal),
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
}

impl Default for ProcessSignals {
    /// 全て既定の動作で、残っているシグナルは無い。
    fn default() -> ProcessSignals {
        ProcessSignals { actions: [Action::default(); COUNT], pending: Vec::new() }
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
}

impl Default for Signals {
    /// 何も止めず、別のスタックは無い。
    fn default() -> Signals {
        Signals { blocked: 0, stack: AltStack::default(), pending: Vec::new(), saved: None, deferred: 0 }
    }
}

impl ProcessSignals {
    /// シグナル `number` の動作を返し、`new` があれば替える。
    ///
    /// # 契約
    /// - 拒む: 1 から 64 の他の番号か、SIGKILL・SIGSTOP の動作を替えようとすれば EINVAL
    /// - 後: 前の動作と、無視することになったシグナル。覚えるのは、カーネルの知る旗と、SIGKILL・SIGSTOP を除いた止めるシグナル @test(signal_calls_match_linux)
    /// - 失敗: 何も変えない @test(signal_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, Option<Action>) -> Result<Replaced, Errno>)]
    pub fn action(&mut self, number: u32, new: Option<Action>) -> Result<Replaced, Errno> {
        let index = number.checked_sub(1).ok_or(Errno::Invalid)?;
        let slot = usize::try_from(index).ok().and_then(|index| self.actions.get_mut(index)).ok_or(Errno::Invalid)?;
        let old = *slot;
        let mut ignored = None;
        if let Some(new) = new {
            if KERNEL_ONLY >> index & 1 != 0 {
                return Err(Errno::Invalid);
            }
            *slot = Action { flags: new.flags & ACTION_FLAGS, mask: new.mask & !KERNEL_ONLY, ..new };
            ignored = Signal::numbered(number).filter(|signal| self.ignores(*signal));
        }
        Ok(Replaced { old, ignored })
    }

    /// 実行するファイルが入れ替わる。
    ///
    /// # 契約
    /// - 後: 無視している動作は無視のまま、他は既定の動作になり、旗と止めるシグナルは無い @test(running_programs_match_linux)
    pub fn execute(&mut self) {
        for action in &mut self.actions {
            let handler = if action.handler == IGNORE { IGNORE } else { Action::default().handler };
            *action = Action { handler, ..Action::default() };
        }
    }

    /// 無視でない動作を既定にし、旗と戻り先と止めるシグナルを消す (CLONE_CLEAR_SIGHAND)。
    ///
    /// # 契約
    /// - 後: どの番号も、無視か既定で、他の欄は 0 @test(sake-linux-core signals::tests::cleared_handlers_keep_only_ignoring)
    pub fn reset(&mut self) {
        for action in &mut self.actions {
            let handler = if action.handler == IGNORE { IGNORE } else { DEFAULT };
            *action = Action { handler, ..Action::default() };
        }
    }

    /// 写したプロセスのもの。
    ///
    /// # 契約
    /// - 後: 動作は同じで、残っているシグナルは無い @test(processes_behave_like_linux)
    #[must_use]
    pub const fn forked(&self) -> ProcessSignals {
        ProcessSignals { actions: self.actions, pending: Vec::new() }
    }

    /// プロセスの列に残るシグナルの並び。
    ///
    /// # 契約
    /// - 後: 番号 1 を最下位のビットとする並び @test(sake-linux-core signals::tests::the_queues_are_told_apart)
    #[must_use]
    pub fn queued(&self) -> u64 {
        let mut set = 0;
        for waiting in &self.pending {
            set |= waiting.signal.bit();
        }
        set
    }

    /// プロセスの列に残るシグナルの数。
    #[must_use]
    pub const fn waiting(&self) -> usize {
        self.pending.len()
    }

    /// シグナル `signal` の動作。
    fn disposition(&self, signal: Signal) -> Action {
        self.actions.get(usize::from(signal.number().wrapping_sub(1))).copied().absent_default(Absent::Unset)
    }

    /// 今の動作が、シグナル `signal` を捨てるものか。
    fn ignores(&self, signal: Signal) -> bool {
        let handler = self.disposition(signal).handler;
        handler == IGNORE || handler == DEFAULT && signal.default_action() == DefaultAction::Ignored
    }

    /// シグナル `signal` の動作が既定か。
    #[must_use]
    pub fn defaults(&self, signal: Signal) -> bool {
        self.disposition(signal).handler == DEFAULT
    }

    /// 子が止まるか続くことを SIGCHLD で知らせてほしいか。
    #[must_use]
    pub fn hears_stops(&self) -> bool {
        let action = self.disposition(Signal::CHILD);
        action.handler != IGNORE && action.flags & NO_STOP_NOTICE == 0
    }

    /// 子が終わったとき、親が待つまで残すか。
    ///
    /// # 契約
    /// - 後: SIGCHLD を無視するか SA_NOCLDWAIT なら残さない @test(processes_behave_like_linux)
    #[must_use]
    pub fn keeps_children(&self) -> bool {
        let action = self.disposition(Signal::CHILD);
        action.handler != IGNORE && action.flags & NO_CHILD_WAIT == 0
    }

    /// シグナル `signal` の動作を既定に戻し、止めるのをやめる (枠を置けなかったとき)。
    ///
    /// # 契約
    /// - 後: `signal` は次に配ると終わらせる @test(handlers_run_like_linux)
    pub fn surrender(&mut self, signal: Signal) {
        if let Some(action) = self.actions.get_mut(usize::from(signal.number().wrapping_sub(1))) {
            action.handler = DEFAULT;
        }
    }
}

impl Signals {

    /// 実行するファイルが入れ替わる。動作は [`ProcessSignals::execute`] が替える。
    ///
    /// # 契約
    /// - 後: 別のスタックは無い。止めているシグナルは変わらない @test(running_programs_match_linux)
    pub const fn execute(&mut self) {
        self.stack = AltStack { start: 0, size: 0, flags: self.stack.flags & AUTO_DISARM };
    }

    /// 無視することになったシグナル `signal` が残っていれば捨てる。
    ///
    /// # 契約
    /// - 後: `signal` は両方の列に残っていない @test(signal_calls_match_linux)
    pub fn discard(&mut self, process: &mut ProcessSignals, signal: Signal) {
        self.pending.retain(|waiting| waiting.signal != signal);
        process.pending.retain(|waiting| waiting.signal != signal);
    }

    /// 止めているシグナル。
    ///
    /// # 契約
    /// - 後: 番号 1 を最下位のビットとする並び @test(signal_calls_match_linux)
    #[must_use]
    pub const fn blocked(&self) -> u64 {
        self.blocked
    }

    /// 止めているシグナルを `set` で替える。
    ///
    /// # 契約
    /// - 後: 足す・外す・置き換える。SIGKILL と SIGSTOP は止まらない @test(signal_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, Change, u64))]
    pub const fn block(&mut self, change: Change, set: u64) {
        let set = set & !KERNEL_ONLY;
        self.blocked = match change {
            Change::Block => self.blocked | set,
            Change::Unblock => self.blocked & !set,
            Change::Replace => set,
        };
    }

    /// スタックポインタが `pointer` のときに見える、別のスタックの設定。
    ///
    /// # 契約
    /// - 後: 先頭とバイト数と、使わない・その上で動いている・配るときに外すの旗 @test(signal_calls_match_linux)
    #[must_use]
    pub const fn stack(&self, pointer: u64) -> AltStack {
        let state = if self.stack.size == 0 {
            DISABLED
        } else if self.stack.holds(pointer) {
            ON_STACK
        } else {
            0
        };
        AltStack { flags: state | self.stack.flags & AUTO_DISARM, ..self.stack }
    }

    /// 呼んだスレッドの様子が `standing` のときに、別のスタックを `new` に替える。
    ///
    /// # 契約
    /// - 拒む: 別のスタックの上で動いていれば EPERM、知らない旗なら EINVAL、小さ過ぎれば ENOMEM
    /// - 後: `new` を覚える。使わない旗なら先頭とバイト数は 0 @test(signal_calls_match_linux)
    /// - 失敗: 何も変えない @test(signal_calls_match_linux)
    pub const fn set_stack(&mut self, new: AltStack, standing: Standing) -> Result<(), Errno> {
        if self.stack.holds(standing.pointer) {
            return Err(Errno::NotPermitted);
        }
        let mode = new.flags & !AUTO_DISARM;
        if mode != 0 && mode != ON_STACK && mode != DISABLED {
            return Err(Errno::Invalid);
        }
        if self.stack.start == new.start && self.stack.size == new.size && self.stack.flags == new.flags {
            return Ok(());
        }
        if mode == DISABLED {
            self.stack = AltStack { start: 0, size: 0, flags: new.flags };
            return Ok(());
        }
        if new.size < standing.smallest {
            return Err(Errno::NoMemory);
        }
        self.stack = new;
        Ok(())
    }

    /// シグナル `signal` を止めているか。
    #[flux_rs::spec(fn(&Self, Signal) -> bool)]
    const fn blocks(&self, signal: Signal) -> bool {
        self.blocked & signal.bit() != 0
    }

    /// シグナル `signal` を送る。
    ///
    /// # 契約
    /// - 後: 止めていないシグナルは、捨てる動作なら捨て、既定が終わりなら `Ends` (残らない)。他は [`Signals::post`] @test(handlers_run_like_linux) @test(writing_without_a_reader_matches_linux)
    pub fn send(&mut self, process: &mut ProcessSignals, signal: Signal, cause: Cause, queue: Queue) -> Sent {
        if !self.blocks(signal) && process.defaults(signal) && signal.default_action() == DefaultAction::Ends {
            return Sent::Ends;
        }
        self.post(process, signal, cause, queue)
    }

    /// シグナル `signal` を、配るまで `queue` の列に残す。
    ///
    /// # 契約
    /// - 後: 止めておらず捨てる動作なら捨てる。他は残る。実時間でないシグナルは、同じ列に同じものが残っていれば前のもの。続けるシグナルと止めるシグナルは、互いに残っているものを両方の列から捨てる。実時間シグナルが両方の列で [`PENDING_LIMIT`] 個残っていれば `Full` で、そのシグナルが一つも残っていなければ一つ置く @test(signals_are_sent_like_linux)
    pub fn post(&mut self, process: &mut ProcessSignals, signal: Signal, cause: Cause, queue: Queue) -> Sent {
        if signal == Signal::CONTINUE {
            self.pending.retain(|waiting| STOPPING & waiting.signal.bit() == 0);
            process.pending.retain(|waiting| STOPPING & waiting.signal.bit() == 0);
        } else if STOPPING & signal.bit() != 0 {
            self.discard(process, Signal::CONTINUE);
        }
        if !self.blocks(signal) && process.ignores(signal) {
            return Sent::Passed;
        }
        let same = |waiting: &Waiting| waiting.signal == signal;
        let full = signal >= Signal::REALTIME && self.queued(process) >= PENDING_LIMIT;
        let present = self.pending.iter().any(same) || process.pending.iter().any(same);
        let repeats = match queue {
            Queue::Thread => self.pending.iter().any(same),
            Queue::Process => process.pending.iter().any(same),
        };
        if signal < Signal::REALTIME && repeats {
            return Sent::Passed;
        }
        if !(full && present) {
            let waiting = Waiting { signal, cause };
            match queue {
                Queue::Thread => self.pending.push(waiting),
                Queue::Process => process.pending.push(waiting),
            }
        }
        if full { Sent::Full } else { Sent::Passed }
    }

    /// 一つの列で次に配るシグナルの位置。命令の失敗が先、他は番号の小さい順、同じ番号は送った順。`takes` が偽のものは数えない。
    fn first(list: &[Waiting], takes: impl Fn(Signal) -> bool) -> Option<(usize, &Waiting)> {
        let mut first: Option<(usize, &Waiting)> = None;
        for (index, waiting) in list.iter().enumerate() {
            if takes(waiting.signal) && first.is_none_or(|(_, other)| waiting.order() < other.order()) {
                first = Some((index, waiting));
            }
        }
        first
    }

    /// 次に配るシグナルの列と位置と中身。止めていないもののうち、スレッドの列が先。
    fn next(&self, process: &ProcessSignals) -> Option<(Queue, usize, Signal)> {
        let takes = |signal| !self.blocks(signal);
        match Self::first(&self.pending, takes) {
            Some((index, waiting)) => Some((Queue::Thread, index, waiting.signal)),
            None => Self::first(&process.pending, |signal| takes(signal) && self.shares(signal)).map(|(index, waiting)| (Queue::Process, index, waiting.signal)),
        }
    }

    /// 列 `queue` の `index` 番目を取り出す。
    fn take(&mut self, process: &mut ProcessSignals, queue: Queue, index: usize) -> Waiting {
        match queue {
            Queue::Thread => self.pending.remove(index),
            Queue::Process => process.pending.remove(index),
        }
    }

    /// 残っていて止めていないシグナルを、配る順に一つ取り出す。捨てる動作のものは捨てる。
    ///
    /// # 契約
    /// - 後: ゲストの関数が受けるか、終わらせるか、止めるシグナル @test(handlers_run_like_linux) @test(signals_are_sent_like_linux)
    pub fn due(&mut self, process: &mut ProcessSignals) -> Option<Due> {
        while let Some((queue, index, _)) = self.next(process) {
            let Waiting { signal, cause } = self.take(process, queue, index);
            if process.ignores(signal) {
                continue;
            }
            return Some(match (process.disposition(signal).handler, signal.default_action()) {
                (DEFAULT, DefaultAction::Stops) => Due::Stops(signal),
                (DEFAULT, DefaultAction::Ends | DefaultAction::Ignored) => Due::Ends(signal),
                _ => Due::Catch(signal, cause),
            });
        }
        None
    }

    /// 次に配るものが止める既定の動作なら、取り出す。待っている呼び出しを中断せずに止めるために使う。
    ///
    /// # 契約
    /// - 後: 次に配るのが止めるシグナルのときだけ、それを取り除いて返す @test(processes_behave_like_linux)
    pub fn take_stop(&mut self, process: &mut ProcessSignals) -> Option<Signal> {
        let (queue, index, signal) = self.next(process)?;
        if !process.defaults(signal) || signal.default_action() != DefaultAction::Stops {
            return None;
        }
        self.take(process, queue, index);
        Some(signal)
    }

    /// 待っている呼び出しを中断するシグナルがあれば、その呼び出しをやり直す動作か。
    ///
    /// # 契約
    /// - 後: 残っていて止めていない、捨てないシグナルのうち、次に配るものの `SA_RESTART` @test(handlers_run_like_linux)
    #[must_use]
    pub fn interrupting(&self, process: &ProcessSignals) -> Option<bool> {
        let takes = |signal| !self.blocks(signal) && !process.ignores(signal);
        let first = Self::first(&self.pending, takes).or_else(|| Self::first(&process.pending, |signal| takes(signal) && self.shares(signal)));
        first.map(|(_, waiting)| process.disposition(waiting.signal).flags & RESTARTS != 0)
    }

    /// 配っていないシグナルがあるか (止めているものも)。
    #[must_use]
    pub const fn any_pending(&self, process: &ProcessSignals) -> bool {
        !self.pending.is_empty() || !process.pending.is_empty()
    }

    /// 残っていて、止めているシグナル (rt_sigpending)。
    ///
    /// # 契約
    /// - 後: 番号 1 を最下位のビットとする並び @test(handlers_run_like_linux)
    #[must_use]
    pub fn pending(&self, process: &ProcessSignals) -> u64 {
        let mut set = process.queued();
        for waiting in &self.pending {
            set |= waiting.signal.bit();
        }
        set & self.blocked
    }

    /// 残っているシグナルの数。
    ///
    /// # 契約
    /// - 後: 両方の列の数 @test(sake-linux-core signals::tests::the_queues_are_told_apart)
    #[must_use]
    pub const fn queued(&self, process: &ProcessSignals) -> usize {
        self.pending.len().saturating_add(process.pending.len())
    }

    /// `/proc/<番号>/stat` の並び: スレッドの列に残るもの、止めているもの、無視するもの、関数へ配るもの。
    ///
    /// # 契約
    /// - 後: 番号 1 を最下位のビットとする四つの並び @test(processes_behave_like_linux) @test(sake-linux-core signals::tests::the_masks_follow_the_actions)
    #[must_use]
    pub fn masks(&self, process: &ProcessSignals) -> [u64; 4] {
        let (mut pending, mut ignored, mut caught) = (0, 0, 0);
        for waiting in &self.pending {
            pending |= waiting.signal.bit();
        }
        let mut bit = 1u64;
        for action in &process.actions {
            if action.handler == IGNORE {
                ignored |= bit;
            } else if action.handler != DEFAULT {
                caught |= bit;
            }
            bit = bit.wrapping_shl(1);
        }
        [pending, self.blocked, ignored, caught]
    }

    /// 呼び出しの間だけ、止めるシグナルを `set` にする。
    ///
    /// # 契約
    /// - 後: [`Signals::unsuspend`] か、次に配るシグナルの枠が、前の並びに戻す @test(handlers_run_like_linux)
    pub const fn suspend(&mut self, set: u64) {
        if self.saved.is_none() {
            self.saved = Some(self.blocked);
        }
        self.blocked = set & !KERNEL_ONLY;
    }

    /// 呼び出しの間だけ替えた、止めるシグナルを戻す。
    ///
    /// # 契約
    /// - 後: [`Signals::suspend`] の前の並び @test(handlers_run_like_linux)
    pub const fn unsuspend(&mut self) {
        if let Some(saved) = self.saved.take() {
            self.blocked = saved;
        }
    }

    /// 写したプロセスの設定。
    ///
    /// # 契約
    /// - 後: 止めるシグナルと別のスタックは同じで、残っているシグナルは無い @test(processes_behave_like_linux)
    #[must_use]
    pub const fn forked(&self) -> Signals {
        Signals { blocked: self.blocked, stack: self.stack, pending: Vec::new(), saved: None, deferred: 0 }
    }

    /// 同じメモリに作ったスレッドの設定。
    ///
    /// # 契約
    /// - 後: 止めるシグナルは同じで、別のスタックは無く、残っているシグナルは無い @test(sake-linux-core signals::tests::a_new_thread_keeps_only_the_mask)
    #[must_use]
    pub const fn spawned(&self) -> Signals {
        Signals { blocked: self.blocked, stack: AltStack { start: 0, size: 0, flags: DISABLED }, pending: Vec::new(), saved: None, deferred: 0 }
    }

    /// 長でないスレッドが、長の止めていないシグナルを長に任せる。`leader` は長の設定で、`None` は任せる長が居ない。
    ///
    /// # 契約
    /// - 後: プロセスの列のうち、`leader` の止めていないものは配らない @test(sake-linux-core signals::tests::the_leader_takes_the_process_signals_it_does_not_block)
    pub const fn defer(&mut self, leader: Option<&Signals>) {
        self.deferred = match leader {
            Some(leader) => !leader.blocked,
            None => 0,
        };
    }

    /// このスレッドが、プロセスの列の `signal` を取るか。
    const fn shares(&self, signal: Signal) -> bool {
        self.deferred & signal.bit() == 0
    }

    /// このスレッドだけに残っているシグナルの数。
    #[must_use]
    pub const fn private(&self) -> usize {
        self.pending.len()
    }

    /// 命令の失敗のシグナル `signal` が何をするか。
    ///
    /// # 契約
    /// - 後: 既定の動作なら終わらせる。止めているか無視していても、命令の失敗は先へ進めないので終わらせる。他はゲストの関数が処理する @test(signal_calls_match_linux)
    #[must_use]
    pub fn fate(&self, process: &ProcessSignals, signal: Signal) -> Fate {
        let handler = process.disposition(signal).handler;
        if handler == DEFAULT || handler == IGNORE || self.blocks(signal) { Fate::Ends } else { Fate::Handled }
    }

    /// シグナル `signal` をゲストの関数へ配る。関数が受けないなら `None`。
    ///
    /// # 契約
    /// - 後: 関数と、配る前の状態。`SA_RESETHAND` なら動作は既定に戻る @test(handlers_run_like_linux)
    pub fn catch(&mut self, process: &mut ProcessSignals, signal: Signal) -> Option<Caught> {
        if self.fate(process, signal) == Fate::Ends {
            return None;
        }
        let number = signal.number();
        let bit = signal.bit();
        let (blocked, stack) = (self.saved.take().absent(Absent::Unset, self.blocked), self.stack);
        let action = process.actions.get_mut(usize::from(number.wrapping_sub(1)))?;
        let caught = Caught {
            number,
            handler: action.handler,
            restorer: (action.flags & RESTORER != 0).then_some(action.restorer),
            detailed: action.flags & DETAILED != 0,
            alternate: action.flags & ALTERNATE != 0,
            blocked,
            stack,
            during: action.mask | if action.flags & NOT_DEFERRED == 0 { bit } else { 0 },
        };
        if action.flags & ONCE != 0 {
            action.handler = DEFAULT;
        }
        Some(caught)
    }

    /// `caught` の枠を置き終えた。
    ///
    /// # 契約
    /// - 後: 動作の止めるシグナルを足して止め、配るときに外す旗の別のスタックは無くなる @test(handlers_run_like_linux)
    pub const fn entered(&mut self, caught: &Caught) {
        self.block(Change::Block, caught.during);
        if self.stack.flags & AUTO_DISARM != 0 {
            self.stack = AltStack { start: 0, size: 0, flags: DISABLED };
        }
    }
}

#[cfg(test)]
mod tests;
