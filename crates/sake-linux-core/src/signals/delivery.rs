//! 待っているシグナルを選び、届ける。

use sake_num::{Absent, OrAbsent as _};
use crate::signal::{DefaultAction, Signal};
use super::Cause;
use super::{KERNEL_ONLY, DEFAULT, IGNORE, DISABLED, AUTO_DISARM, ALTERNATE, DETAILED, RESTORER, RESTARTS, NOT_DEFERRED, ONCE, Caught, AltStack, Change, Fate, Queue, Waiting, Due, ProcessSignals, Signals};

impl Signals {
    /// 残っていて止めていないシグナルを、配る順に一つ取り出す。捨てる動作のものは捨てる。
    ///
    /// # 契約
    /// - 後: ゲストの関数が受けるか、終わらせるか、止めるシグナル @test(handlers_run_like_linux) @test(signals::signals_are_sent_like_linux)
    pub fn due(&mut self, process: &mut ProcessSignals) -> Option<Due> {
        // (SIGKILL は、加わる停止より先)
        if !self.killed(process)
            && let Some(signal) = self.trap.take()
        {
            return Some(Due::Traps(signal));
        }
        while let Some((queue, index, _)) = self.next(process) {
            let Waiting { signal, cause } = self.take(process, queue, index);
            // (SIGKILL は知らせずに終わらせる)
            if self.traced && signal != Signal::KILL {
                return Some(Due::Reports(signal, cause));
            }
            if let Some(due) = Self::disposed(process, signal, cause) {
                return Some(due);
            }
        }
        None
    }

    /// シグナル `signal` の動作。捨てるものは `None`。
    fn disposed(process: &ProcessSignals, signal: Signal, cause: Cause) -> Option<Due> {
        if process.ignores(signal) || process.shields(signal) {
            return None;
        }
        Some(match (process.disposition(signal).handler, signal.default_action()) {
            (DEFAULT, DefaultAction::Stops) => Due::Stops(signal),
            (DEFAULT, DefaultAction::Ends | DefaultAction::Ignored) => Due::Ends(signal),
            _ => Due::Catch(signal, cause),
        })
    }

    /// 追う側が注ぎ込んだシグナル `signal` の動作。止めていれば列に戻す (外れたらもう一度知らせる)。
    ///
    /// # 契約
    /// - 後: 止めておらず捨てる動作でなければ、その動作 @test(sake-linux-core signals::tests::traced_signals_are_reported)
    pub fn inject(&mut self, process: &mut ProcessSignals, signal: Signal, cause: Cause) -> Option<Due> {
        if self.blocks(signal) {
            match self.post(process, signal, cause, super::Queue::Thread) {
                super::Sent::Ends | super::Sent::Passed | super::Sent::Full => {}
            }
            return None;
        }
        Self::disposed(process, signal, cause)
    }

    /// シグナル `signal` の動作が、中断した呼び出しをやり直すもの (`SA_RESTART`) か。
    ///
    /// # 契約
    /// - 後: 動作の旗の通り @test(ptrace_behaves_like_linux) @test(sake-linux-core signals::tests::traced_signals_are_reported)
    #[must_use]
    pub fn restarts(process: &ProcessSignals, signal: Signal) -> bool {
        process.disposition(signal).flags & RESTARTS != 0
    }

    /// SIGKILL が残っているか。
    #[must_use]
    pub fn killed(&self, process: &ProcessSignals) -> bool {
        self.pending.iter().chain(&process.pending).any(|waiting| waiting.signal == Signal::KILL)
    }

    /// 次に配るものが止める既定の動作なら、取り出す。待っている呼び出しを中断せずに止めるために使う。
    ///
    /// # 契約
    /// - 後: 次に配るのが止めるシグナルのときだけ、それを取り除いて返す @test(processes_behave_like_linux)
    pub fn take_stop(&mut self, process: &mut ProcessSignals) -> Option<Signal> {
        let (queue, index, signal) = self.next(process)?;
        // (追われていれば、待つ呼び出しを中断して知らせる)
        // (rt_sigtimedwait は、止まって続けた後に EINTR で戻るので、中断して止める)
        if self.traced || self.awaited != 0 || !process.defaults(signal) || process.shields(signal) || signal.default_action() != DefaultAction::Stops {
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
        // (加わる停止は、呼び出しを中断して、後でやり直す)
        if self.trap.is_some() {
            return Some(true);
        }
        let takes = |signal| !self.holds_back(signal) && (self.traced || !process.ignores(signal) && !process.shields(signal));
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
        [pending, self.blocked & !self.awaited, ignored, caught]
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

    /// 追う側の見る、止めるシグナル。呼び出しの間だけ替えていれば、前の並び。
    ///
    /// # 契約
    /// - 後: [`Signals::suspend`] の後は、その前の並び @test(sake-linux-core signals::tests::a_tracer_sees_and_replaces_the_mask)
    #[must_use]
    pub fn mask(&self) -> u64 {
        self.saved.absent(Absent::Unset, self.blocked)
    }

    /// 追う側が止めるシグナルを `set` にする。
    ///
    /// # 契約
    /// - 後: SIGKILL と SIGSTOP の他は `set` で、呼び出しの間だけ替える前の並びは忘れる @test(sake-linux-core signals::tests::a_tracer_sees_and_replaces_the_mask)
    pub const fn set_mask(&mut self, set: u64) {
        self.saved = None;
        self.block(Change::Replace, set);
    }

    /// 列 `queue` の送った順で `index` 番目の、残っているシグナル。
    ///
    /// # 契約
    /// - 後: 列の外は `None`。何も取り出さない @test(sake-linux-core signals::tests::a_tracer_peeks_the_queues_in_order)
    #[must_use]
    pub fn waiting(&self, process: &ProcessSignals, queue: Queue, index: usize) -> Option<(Signal, Cause)> {
        let list = match queue {
            Queue::Thread => &self.pending,
            Queue::Process => &process.pending,
        };
        list.get(index).map(|waiting| (waiting.signal, waiting.cause))
    }

    /// 写したプロセスの設定。
    ///
    /// # 契約
    /// - 後: 止めるシグナルと別のスタックは同じで、残っているシグナルは無い @test(processes_behave_like_linux)
    #[must_use]
    pub const fn forked(&self) -> Signals {
        Signals { blocked: self.blocked, stack: self.stack, pending: Vec::new(), saved: None, deferred: 0, traced: false, trap: None, awaited: 0 }
    }

    /// 同じメモリに作ったスレッドの設定。
    ///
    /// # 契約
    /// - 後: 止めるシグナルは同じで、別のスタックは無く、残っているシグナルは無い @test(sake-linux-core signals::tests::a_new_thread_keeps_only_the_mask)
    #[must_use]
    pub const fn spawned(&self) -> Signals {
        Signals { blocked: self.blocked, stack: AltStack { start: 0, size: 0, flags: DISABLED }, pending: Vec::new(), saved: None, deferred: 0, traced: false, trap: None, awaited: 0 }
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
    pub(super) const fn shares(&self, signal: Signal) -> bool {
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
