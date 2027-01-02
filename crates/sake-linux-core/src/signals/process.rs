//! プロセスで分け合うシグナルの扱い。

use super::*;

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
        ProcessSignals { actions: self.actions, pending: Vec::new(), unkillable: false }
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
    pub(super) fn disposition(&self, signal: Signal) -> Action {
        self.actions.get(usize::from(signal.number().wrapping_sub(1))).copied().absent_default(Absent::Unset)
    }

    /// 今の動作が、シグナル `signal` を捨てるものか。
    #[must_use]
    pub fn ignores(&self, signal: Signal) -> bool {
        let handler = self.disposition(signal).handler;
        handler == IGNORE || handler == DEFAULT && signal.default_action() == DefaultAction::Ignored
    }

    /// シグナル `signal` の動作が既定か。
    #[must_use]
    pub fn defaults(&self, signal: Signal) -> bool {
        self.disposition(signal).handler == DEFAULT
    }

    /// このプロセスは PID の名前空間の番号 1。
    ///
    /// # 契約
    /// - 後: 命令の失敗が動作を戻すまで、[`ProcessSignals::shields`] と [`ProcessSignals::refuses`] が効く @test(sake-linux-core signals::process::tests::the_first_process_of_a_namespace_is_shielded)
    pub const fn protect(&mut self) {
        self.unkillable = true;
    }

    /// 残っていたシグナル `signal` を、番号 1 なので捨てるか。SIGKILL と SIGSTOP は、残っていれば外から送られたもの。
    ///
    /// # 契約
    /// - 後: 番号 1 で動作が既定の、SIGKILL と SIGSTOP でないもの @test(sake-linux-core signals::process::tests::the_first_process_of_a_namespace_is_shielded)
    #[must_use]
    pub fn shields(&self, signal: Signal) -> bool {
        self.unkillable && self.defaults(signal) && KERNEL_ONLY & signal.bit() == 0
    }

    /// 送られた `cause` のシグナル `signal` を、番号 1 なので受け付けないか。
    ///
    /// # 契約
    /// - 後: 番号 1 で動作が既定のもの。ただし、名前空間の外 (送った番号が 0) かカーネルからの SIGKILL と SIGSTOP は受ける @test(sake-linux-core signals::process::tests::the_first_process_of_a_namespace_is_shielded)
    #[must_use]
    pub fn refuses(&self, signal: Signal, cause: Cause) -> bool {
        let inside = match cause {
            Cause::Sent { process, .. } | Cause::Directed { process, .. } => process.number() != 0,
            Cause::Kernel | Cause::Trapped { .. } | Cause::Child { .. } | Cause::Fault { .. } | Cause::Syscall { .. } | Cause::Rewritten { .. } | Cause::Timer { .. } | Cause::Ready { .. } => false,
        };
        self.unkillable && self.defaults(signal) && (KERNEL_ONLY & signal.bit() == 0 || inside)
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
        // (カーネルが必ず届けるシグナルは、番号 1 も終わらせる)
        self.unkillable = false;
    }
}

#[cfg(test)]
mod tests;
