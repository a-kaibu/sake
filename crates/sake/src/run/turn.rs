//! 一切れ動かし、待ち、終える。

use super::*;

impl<H: Host, X: Executor, L: Leaves> Runtime<H, X, L> {
    /// kome の時刻をホストの時刻まで進め、その時刻までの期限を全て処理し終える。
    ///
    /// kome は一度の advance で処理する期限の数に目安を持ち、残れば `more` を返す。その途中の状態
    /// (ある期限は処理し、より早い時刻の別の期限はまだ) で互換層を呼ぶと、サービスの呼び出し・I/O の完了・
    /// 入力が、どこで区切ったかによって過ぎた期限の前にも後にも入り、ゲストの結果が目安で変わる (レビュー
    /// ada52fb7 §1 P1: 期限を一件ずつ処理すると、過ぎた待ちの期限より先に SetEvent が入った)。そこで、
    /// 残りが無くなるまで同じ時刻で呼び直す。生じた Effect は kome の列に溜まり (席は待ちを作ったときに
    /// 取ってある)、呼び出し側が後で全て処理する。互換層が見る kome の状態には、処理し残した過ぎた期限が無い。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: kome の時刻をホストの時刻まで進め、その時刻までの期限を全て処理した (kome の advance を more が偽になるまで呼んだ) @test(sake::deadlines deadlines::every_batch_size_times_out_the_wait_before_the_event_is_set) @test(sake::deadlines deadlines::splitting_deadlines_changes_no_outcome)
    /// - 失敗: 変えうる self.state.clock_steps, self.executor, self.host, self.kernel — 時刻を読んだ後で進める途中で止まる (計測器は進めた枠を閉じる)
    pub(super) fn advance(&mut self) -> Result<(), End> {
        self.state.clock_steps = self.state.steps;
        self.state.drawn.timed();
        let now = self.host.now();
        loop {
            let open = self.enter(Frame::Kome(KomeOp::Advance));
            let advanced = self.keeper.advance(&mut self.kernel, now);
            self.leave(open);
            if !advanced?.more() {
                return Ok(());
            }
        }
    }

    /// 実行権を返した後の時刻の進め: 前に時計を読んでから一定の仕事をしていれば ([`sake_host::Uncounted::is_due`])
    /// [`Runtime::advance`] で時計を読んで進め、そうでなければ時刻をそのままにする。
    ///
    /// 時計を読むのはホストの呼び出し (V8 では JS と Wasm の行き来) で、API を一度呼ぶたびに読むと実ゲームの
    /// 実行の数 % を占めた (NScripter の体験版で 25 万回)。ゲストから見える時刻は、実行した命令の数で
    /// 65536 命令分の仕事ごとに進む刻みになる (Windows の GetTickCount の刻みと同じく、時刻は戻らず、止まり続けない)。
    /// 眠る・待つ前 ([`Runtime::idle`]) と、返した後に回し始めるときは、いつも時計を読む。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: [`sake_host::Uncounted::is_due`] なら、kome の時刻をホストの時刻まで進めて期限を全て処理した。他は何も変えない @test(sake::deadlines deadlines::splitting_deadlines_changes_no_outcome) @test(sake-bench tests::a_clean_table_keeps_every_contract)
    pub(super) fn advance_when_due(&mut self) -> Result<(), End> {
        if !self.state.drawn.is_due((Since { from: self.state.clock_steps, to: self.state.steps }).passed()) {
            return Ok(());
        }
        self.advance()
    }

    /// 時刻を進めてから互換層を作る。
    pub(super) fn start(&mut self, image: Executable, program: Program<'_>, options: Options) -> Result<Windows, End> {
        self.advance()?;
        self.leaves.split().1.start(program.fonts, program.font_list, &options)?;
        let settings = (options, self.leaves.shelf());
        Windows::start(&mut self.env(), image, program, settings)
    }

    /// 実行権を借りて命令を実行し、止まった理由を処理する。実行した数を返す。
    #[flux_rs::spec(fn(&mut Self, &mut Windows, RunPermit) -> Result<u64, End>)]
    pub(super) fn slice(&mut self, win: &mut Windows, permit: RunPermit) -> Result<u64, End> {
        let thread = permit.thread();
        win.enter_thread(&self.kernel, thread)?;
        if let Some((cpu, gate)) = win.segmented(thread) {
            return self.slice16(win, permit, cpu, gate);
        }
        if let Some(cpu) = win.task64(thread) {
            return self.slice64(win, permit, cpu);
        }
        let mut cpu = win.cpu(thread).ok_or(End::Broken(Broken::State("実行権を得たスレッドの状態が無い")))?;
        let budget = Allowance { granted: permit.budget().get(), limit: self.state.step_limit, used: self.state.steps }.allowed();
        // ゲストの PeekMessageA が読む「列が空」の印は、タイマーの期限を過ぎていれば実行の前に消す。
        let (mut env, mut loans) = self.lent_env();
        loans.gui().clock_reached(win, &mut env)?;
        win.show_clock(&mut self.env(), thread)?;
        let (ran, broken, fault) = self.execute(win, &permit, &mut cpu, budget);
        let ran = ran.map_err(|broken| End::Broken(Broken::Executor(broken)))?;
        if let Some(broken) = broken {
            return Err(End::Broken(Broken::Memory(broken)));
        }
        self.state.steps = Tally { sum: self.state.steps, more: ran.steps }.total();
        self.host.ran(self.state.drawn.with(ran.steps));
        win.set_cpu(thread, cpu)?;
        let stop = match ran.exit {
            // 貸した量を使い切った。手前で止めたのは実行の手数の上限 (Options::step_limit) で、
            // そのときは実行を譲ったとして返す (実行はこの後 StepLimit で終わる)。
            Exit::Budget if ran.steps >= permit.budget().get() => Stop::BudgetExhausted,
            Exit::Budget => Stop::Yielded,
            Exit::Fault(_) => Stop::Fault(fault.ok_or(End::Broken(Broken::State("メモリの失敗の理由が無い")))?),
            Exit::Gate(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) => Stop::Trap,
        };
        match self.hand_in(win, permit, stop, ran.steps)? {
            ThreadFate::Ready | ThreadFate::Exited(_) => return Ok(ran.steps),
            ThreadFate::Servicing => {}
        }
        let steps = ran.steps;
        let service = self.enter(Frame::Phase(Phase::Service));
        // 入口の名前を引くのは計るときだけ (計らなければ枠に入らないので、名前は使わない)。
        let frame = match ran.exit {
            Exit::Gate(addr) if X::METERED => win.gate_frame(addr),
            Exit::Gate(_) => Frame::Gate(sake_meter::Gate::Unknown),
            Exit::Budget | Exit::Fault(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) => Frame::Phase(Phase::Exception),
        };
        let open = self.enter(frame);
        let captured = match ran.exit {
            Exit::Gate(addr) if X::METERED => self.call_begin(win, &cpu, addr),
            Exit::Gate(_) | Exit::Budget | Exit::Fault(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) => None,
        };
        let serviced = self.entered(win).and_then(|(mut env, mut loans)| match ran.exit {
            Exit::Budget => Err(End::Broken(Broken::State("使い切った実行がサービス中になった"))),
            Exit::Gate(addr) => win.gate(&mut loans, &mut env, thread, addr),
            Exit::Fault(memory_fault) => win.raise_fault(&mut env, thread, cpu.eip, memory_fault, fault),
            Exit::TimeStamp => win.time_stamp(&mut env, thread),
            Exit::LoadSegment(load) => Err(End::Unsupported(Unsupported::Segment { eip: cpu.eip, selector: load.selector() })),
            Exit::Trap(trap) => exception(sake_kernel32_core::exception::trap::Stopped { eip: cpu.eip, trap, mxcsr: cpu.sse.mxcsr() }).and_then(|exception| win.raise(&mut env, thread, exception)),
            Exit::Unsupported(unsupported) => Err(End::Unsupported(Unsupported::instruction(unsupported.eip, &unsupported.bytes, unsupported.len))),
        });
        if let Some(captured) = captured {
            self.call_end(win, thread, captured);
        }
        if let Err(end) = &serviced {
            self.note_stop(win, thread, &cpu, end);
        }
        self.leave(open);
        self.leave(service);
        serviced.map(|()| steps)
    }

    /// 実行できるスレッドが無い。次の出来事の時刻まで時計を進める。終端の時刻の分からない要求があれば、
    /// 眠るならその終端か次の出来事の時刻まで待ち、返すならそれを伝えて返す。見せていない面があれば、次の画面の書き換えの
    /// 時刻 `refresh` も出来事の時刻に数える。`wait` が [`Wait::Return`]
    /// でその時刻がまだ来ていなければ、待たずに返す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 次の出来事の時刻も終端の時刻の分からない要求も無ければ、(眠るなら) 止まったと、(返すなら) 時刻無しで返す。返す指定で、時刻がまだ来ていないか時刻の分からない要求があれば、その時刻と要求の有無を返す @test(unannounced_completions_give_the_same_run_without_idle_waits)。眠る指定で時刻の分からない要求があれば、その終端か次の出来事の時刻まで待って時刻を進める @test(unannounced_completions_give_the_same_run_without_idle_waits)。他はその時刻まで眠って時刻を進める
    /// - 失敗: 変えうる self.state.clock_steps, self.executor, self.host, self.kernel — 眠った後で進める途中で止まる (計測器は進めた枠を閉じる)
    pub(super) fn idle(&mut self, wait: Wait, refresh: Option<Instant>) -> Result<Idle, End> {
        let queued = self.state.inputs.front().map(|(at, _)| *at);
        let (ready, pending) = match self.host.next_ready() {
            Ready::Idle => (None, false),
            Ready::Pending => (None, true),
            Ready::At(at) => (Some(at), false),
        };
        let candidates = [self.kernel.next_deadline(), ready, self.host.next_input(), queued, refresh];
        let next = candidates.into_iter().flatten().min();
        match (wait, next, pending) {
            (Wait::Sleep, None, false) => Ok(Idle::Nothing),
            // 接続した側は、後から入力を渡せる。
            (Wait::Return, None, false) => Ok(Idle::Until { at: None, host: Requests::Settled }),
            (Wait::Return, Some(next), _) if next > self.host.now() => Ok(Idle::Until { at: Some(next), host: if pending { Requests::Unannounced } else { Requests::Settled } }),
            (Wait::Return, None, true) => Ok(Idle::Until { at: None, host: Requests::Unannounced }),
            (Wait::Sleep, until, true) => {
                self.host.await_ready(until);
                self.advance()?;
                Ok(Idle::Advanced)
            }
            (Wait::Sleep, Some(next), false) | (Wait::Return, Some(next), _) => {
                self.host.sleep_until(next);
                self.advance()?;
                Ok(Idle::Advanced)
            }
        }
    }

    /// プロセスが回収された。資源が残っていないことを確かめて、終わり方を返す。
    pub(super) fn finish(&mut self, win: &Windows) -> Result<End, End> {
        // 解放の知らせを全て受け取ってから数える。
        while let Some(effect) = self.poll_effect() {
            match effect {
                Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,
                Effect::ObjectReclaimed { .. } => {}
                Effect::Interrupt { .. }
                | Effect::WaitDone { .. }
                | Effect::ThreadExited { .. }
                | Effect::ProcessExited { .. }
                | Effect::ProcessReclaimed { .. }
                | Effect::IoSubmit { .. }
                | Effect::IoCancel { .. } => return Err(End::Broken(Broken::State("回収の後の知らせ"))),
            }
        }
        let census = self.kernel.census();
        let clean = census.processes() == 0
            && census.threads() == 0
            && census.objects() == 0
            && census.backings() == 0
            && census.timers() == 0
            && census.ios() == 0;
        if !clean || !self.backings.is_empty() || !self.state.outgoing.is_empty() || !self.state.in_flight.is_empty() || win.open_handles() != 0 {
            return Err(End::Broken(Broken::Leak));
        }
        let code = win.exit_code().ok_or(End::Broken(Broken::State("終了コードの無い回収")))?;
        Ok(End::Exited { code, exception: win.exception() })
    }
}
