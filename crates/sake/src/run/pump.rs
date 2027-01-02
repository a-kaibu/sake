//! 転送と入力と画面の更新を、機械とホストの間で運ぶ。

use super::*;

impl<H: Host, X: Executor, L: Leaves> Runtime<H, X, L> {
    /// 互換層が出した出力を渡し先へ移す。
    pub(super) fn flush(&mut self) {
        for output in &self.outputs {
            self.state.standing.note(output);
        }
        match self.delivery {
            Delivery::Host => {
                for output in self.outputs.drain(..) {
                    crate::host::deliver(&mut self.host, output);
                }
            }
            Delivery::Hold(_) => self.held.extend(self.outputs.drain(..)),
        }
    }

    /// 後から書く標準入力へ書くか、閉じる。
    ///
    /// # 契約
    /// - 拒む: 待つスレッドを起こせなければ `End`
    /// - 後: [`Feed::Bytes`] は読む端があれば書き、無ければ [`Written::Unread`] @test(a_session_reads_input_as_it_is_fed)
    pub(crate) fn stdin(&mut self, win: &mut Windows, feed: Feed<'_>) -> Result<Written, End> {
        let (mut env, _) = self.lent_env();
        match feed {
            Feed::Bytes(bytes) => win.feed_input(&mut env, bytes),
            Feed::Close => win.close_input(&mut env).map(|()| Written::All),
        }
    }

    /// 取り出されるのを待つ出力の先頭。
    pub(crate) fn take_output(&mut self) -> Option<Output> {
        self.held.pop_front()
    }

    /// 取り出されるのを待つ出力の数。
    pub(crate) fn held(&self) -> usize {
        self.held.len()
    }

    /// 終わるか、`slice` の命令を実行し終えるか、出力が溜まるか、(`slice.wait` が
    /// [`Wait::Return`] なら) 次の出来事を待つまで回す。
    ///
    /// 返るのは、[`run`] が次の判断へ戻る場所 (実行権を貸す直前) だけである。実行権の途中では
    /// 切らないので、どう区切っても、[`run`] と同じ順に同じ判断をする (スレッドの切り替えも同じ)。
    ///
    /// # 契約
    /// - 拒む: 互換層か kome の失敗なら `End`
    /// - 後: 出力を渡し、Effect と終端と入力を処理し、止める条件 (終わり、ホストの停止、命令の上限、出力の溜まり、命令の予算、待ち) まで実行権を貸して回す。画面の書き換えの時刻ごとに、DC を返していないウィンドウの描いた面もホストへ渡す @test(sake::keptdc keptdc::a_window_drawn_through_a_kept_dc_reaches_the_host)。実行権の途中では切らない
    /// - 順序: 毎周、出力を渡し、Effect、終端、入力の順に処理してから止める条件を見て、画面の書き換えの時刻が来ていれば描いた面を渡し、その後で実行権を貸す
    pub(crate) fn pump(&mut self, win: &mut Windows, slice: Slice) -> Result<Next, End> {
        let mut left = slice.steps;
        if core::mem::take(&mut self.state.returned_idle) {
            self.advance()?;
        }
        loop {
            self.output();
            self.note_progress(win, false);
            let open = self.enter(Frame::Phase(Phase::Effects));
            let drained = self.drain(win);
            self.leave(open);
            if let Some(end) = drained? {
                return Ok(Next::Ended(end));
            }
            let open = self.enter(Frame::Phase(Phase::Collect));
            let collected = self.collect(win);
            self.leave(open);
            collected?;
            for reached in win.renew_timers(&mut self.kernel)? {
                win.enter_thread(&self.kernel, reached.thread)?;
                let (mut env, mut loans) = self.entered(win)?;
                win.ring(&mut loans, &mut env, reached)?;
            }
            let open = self.enter(Frame::Phase(Phase::Inputs));
            let delivered = self.inputs(win);
            self.leave(open);
            delivered?;
            if self.kernel.pending_effects() > 0 {
                continue;
            }
            if self.host.halted() {
                return Ok(Next::Ended(End::Halted));
            }
            if self.state.steps >= self.state.step_limit {
                return Ok(Next::Ended(End::StepLimit));
            }
            let (mut env, mut loans) = self.lent_env();
            let refreshed = gui::refresh(loans.gui(), &mut env);
            self.output();
            if let Delivery::Hold(limit) = self.delivery
                && self.held.len() >= limit.get()
            {
                return Ok(Next::Paused(Pause::Backlog));
            }
            if left == 0 {
                return Ok(Next::Paused(Pause::Budget));
            }
            let open = self.enter(Frame::Kome(KomeOp::Grant));
            let granted = self.kernel.grant(WORKER);
            self.leave(open);
            match granted? {
                Some(permit) => left = Since { from: self.slice(win, permit)?, to: left }.passed(),
                None => match self.idled(slice.wait, self.next_refresh(refreshed))? {
                    Idle::Advanced => {}
                    Idle::Until { at, host } => {
                        self.state.returned_idle = true;
                        return Ok(Next::Paused(Pause::Idle { until: at, host }));
                    }
                    Idle::Nothing => return Ok(Next::Ended(End::Hung)),
                },
            }
        }
    }

    /// 次に画面を書き換える時刻 ([`gui::next_refresh`])。
    fn next_refresh(&self, refreshed: gui::Refreshed) -> Option<Instant> {
        gui::next_refresh(self.leaves.gui(), refreshed)
    }

    /// ホストから届いた入力を届いた順に、次に接続から渡された入力のうち届く時刻の来たものを、
    /// 互換層へ渡す。
    pub(super) fn inputs(&mut self, win: &Windows) -> Result<(), End> {
        // 互換層の時刻 (kome が期限を処理し終えた時刻) まで。ホストの時計がその後に進んでいても、その先の
        // 入力は次に時刻を進めてから渡す (渡す時刻と kome の時刻を揃える)。
        let now = self.kernel.now();
        while let Some(event) = self.host.input(now) {
            self.note_input(&event);
            let (mut env, mut loans) = self.lent_env();
            loans.gui().input(win, &mut env, event)?;
        }
        while let Some((_, event)) = self.state.inputs.pop_front_if(|(at, _)| *at <= now) {
            self.note_input(&event);
            let (mut env, mut loans) = self.lent_env();
            loans.gui().input(win, &mut env, event)?;
        }
        Ok(())
    }

    /// 命令を `steps` 個実行して `stop` で止まった実行権を返し、期限の来た時刻を進め、進んだ分を実行したスレッドの CPU の時間に付ける。
    ///
    /// # 契約
    /// - 前: `permit` はこのカーネルの実行権 @caller
    /// - 拒む: kome が拒めば `End`。実行インスタンスは一つだけなので拒否はランタイムの障害で、実行を止めるので実行権は取り戻さない
    /// - 後: スレッドの次の状態で、進んだ時刻は実行したスレッドの使った時間 @test(sake::guests image::the_default_host_matches_windows) @test(sake::guests procthr::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, win — 返した後で時刻を進められずに止まる
    #[flux_rs::spec(fn(&mut Self, &mut Windows, RunPermit, Stop, u64) -> Result<ThreadFate, End>)]
    pub(super) fn hand_in(&mut self, win: &mut Windows, permit: RunPermit, stop: Stop, steps: u64) -> Result<ThreadFate, End> {
        let thread = permit.thread();
        if matches!(stop, Stop::Trap) {
            self.state.drawn.called();
        }
        let open = self.enter(Frame::Kome(KomeOp::Relinquish));
        let fate = self.kernel.relinquish(permit, stop, Budget::new(steps));
        self.leave(open);
        let fate = fate.map_err(|refused| End::Broken(Broken::Kernel(refused.error())))?;
        let before = self.kernel.now();
        self.advance_when_due()?;
        let now = self.kernel.now();
        if now != before {
            win.charge(thread, Since { from: before.nanos(), to: now.nanos() }.passed())?;
        }
        Ok(fate)
    }
}
