//! thread のシグナルの遮断、代わりのスタック、送りと待ち。

use super::cause::Cause;
use crate::errno::Errno;
use crate::signal::{DefaultAction, Signal};
use super::{KERNEL_ONLY, ON_STACK, DISABLED, AUTO_DISARM, Standing, AltStack, Queue, Waiting, Sent, STOPPING, PENDING_LIMIT, ProcessSignals, Signals};

impl Signals {
    /// 追われるか、追うのをやめられる。
    ///
    /// # 契約
    /// - 後: 追われている間は、捨てる動作のシグナルも残り、配る前に [`super::Due::Reports`] になる @test(sake-linux-core signals::tests::traced_signals_are_reported)
    pub const fn trace(&mut self, traced: bool) {
        self.traced = traced;
        if !traced {
            self.trap = None;
        }
    }

    /// 追われているスレッドに、`signal` のグループの停止に加わらせる。
    ///
    /// # 契約
    /// - 後: 次に [`Signals::due`] が [`super::Due::Traps`] を返し、待っている呼び出しは中断する @test(sake-linux-core signals::tests::a_joined_stop_comes_first)
    pub const fn join_stop(&mut self, signal: Signal) {
        self.trap = Some(signal);
    }

    /// まだ止まっていない停止 (グループの停止か割り込み) があるか。
    #[must_use]
    pub const fn trapped(&self) -> bool {
        self.trap.is_some()
    }

    /// 追われているか。
    #[must_use]
    pub const fn traced(&self) -> bool {
        self.traced
    }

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

    /// カーネルが必ず届けるシグナル `signal` を、このスレッドに残す (`force_sig_info`)。
    ///
    /// # 契約
    /// - 後: 止めているか無視していれば、動作を既定に戻して止めるのをやめる。その後でスレッドの列に残る @test(sake-linux-core seccomp::tests::forced_signals_are_always_due)
    pub fn force(&mut self, process: &mut ProcessSignals, signal: Signal, cause: Cause) {
        if self.blocks(signal) || process.ignores(signal) || process.shields(signal) {
            process.surrender(signal);
            self.block(Change::Unblock, signal.bit());
        }
        match self.post(process, signal, cause, Queue::Thread) {
            Sent::Ends | Sent::Passed | Sent::Full => {}
        }
    }

    /// シグナル `signal` を止めているか。
    #[flux_rs::spec(fn(&Self, Signal) -> bool)]
    pub(super) const fn blocks(&self, signal: Signal) -> bool {
        self.blocked & signal.bit() != 0
    }

    /// シグナル `signal` を送る。
    ///
    /// # 契約
    /// - 後: 止めていないシグナルは、捨てる動作なら捨て、既定が終わりなら `Ends` (残らない)。他は [`Signals::post`] @test(handlers_run_like_linux) @test(writing_without_a_reader_matches_linux)
    pub fn send(&mut self, process: &mut ProcessSignals, signal: Signal, cause: Cause, queue: Queue) -> Sent {
        if (!self.traced || signal == Signal::KILL) && !self.blocks(signal) && !process.refuses(signal, cause) && process.defaults(signal) && signal.default_action() == DefaultAction::Ends {
            return Sent::Ends;
        }
        self.post(process, signal, cause, queue)
    }

    /// シグナル `signal` を、配るまで `queue` の列に残す。
    ///
    /// # 契約
    /// - 後: 止めておらず捨てる動作なら捨てる。他は残る。実時間でないシグナルは、同じ列に同じものが残っていれば前のもの。続けるシグナルと止めるシグナルは、互いに残っているものを両方の列から捨てる。実時間シグナルが両方の列で [`PENDING_LIMIT`] 個残っていれば `Full` で、そのシグナルが一つも残っていなければ一つ置く @test(signals::signals_are_sent_like_linux)
    pub fn post(&mut self, process: &mut ProcessSignals, signal: Signal, cause: Cause, queue: Queue) -> Sent {
        if signal == Signal::CONTINUE {
            self.pending.retain(|waiting| STOPPING & waiting.signal.bit() == 0);
            process.pending.retain(|waiting| STOPPING & waiting.signal.bit() == 0);
        } else if STOPPING & signal.bit() != 0 {
            self.discard(process, Signal::CONTINUE);
        }
        if !self.blocks(signal) && (!self.traced && process.ignores(signal) || (!self.traced || signal == Signal::KILL) && process.refuses(signal, cause)) {
            return Sent::Passed;
        }
        let same = |waiting: &Waiting| waiting.signal == signal;
        let full = signal >= Signal::REALTIME && self.queued(process) >= PENDING_LIMIT;
        let present = self.pending.iter().any(same) || process.pending.iter().any(same);
        let repeats = match queue {
            Queue::Thread => self.pending.iter().any(same),
            Queue::Process => process.pending.iter().any(same),
        };
        // (タイマーのシグナルは、タイマーごとに一つずつ別に残る)
        if signal < Signal::REALTIME && repeats && !matches!(cause, Cause::Timer { .. }) {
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
    pub(super) fn first(list: &[Waiting], takes: impl Fn(Signal) -> bool) -> Option<(usize, &Waiting)> {
        let mut first: Option<(usize, &Waiting)> = None;
        for (index, waiting) in list.iter().enumerate() {
            if takes(waiting.signal) && first.is_none_or(|(_, other)| waiting.order() < other.order()) {
                first = Some((index, waiting));
            }
        }
        first
    }

    /// 次に配るシグナルの列と位置と中身。止めていないもののうち、スレッドの列が先。
    pub(super) fn next(&self, process: &ProcessSignals) -> Option<(Queue, usize, Signal)> {
        let takes = |signal| !self.holds_back(signal);
        match Self::first(&self.pending, takes) {
            Some((index, waiting)) => Some((Queue::Thread, index, waiting.signal)),
            None => Self::first(&process.pending, |signal| takes(signal) && self.shares(signal)).map(|(index, waiting)| (Queue::Process, index, waiting.signal)),
        }
    }

    /// 列 `queue` の `index` 番目を取り出す。
    pub(super) fn take(&mut self, process: &mut ProcessSignals, queue: Queue, index: usize) -> Waiting {
        match queue {
            Queue::Thread => self.pending.remove(index),
            Queue::Process => process.pending.remove(index),
        }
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
