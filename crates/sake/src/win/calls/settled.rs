//! 待ちと転送とスレッドの終わりを、待っていた処理へ伝える。

use super::*;

impl Windows {
    /// 登録してあった待機の結果が確定した。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、待っていない、待ちの種類と結果が合わない、または続きを扱えなければ `End`
    /// - 後: 待ちの種類ごとに結果を扱い (待機の値、眠りの 0、mutex、クリティカルセクション、音、メッセージ、読み書きの結果と最後のエラー)、関数から戻す @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests critsec::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 待ちを取り出した後で止まる @test(an_unmappable_host_failure_stops_the_run)
    pub fn wait_done(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, outcome: WaitOutcome) -> Result<(), End> {
        let waiting = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.pending.take();
        let (pending, frame) = waiting.ok_or(state("待機していないスレッドへの待機の結果"))?;
        if pending.leaves_port() {
            self.own.kernel32.ports.runs(thread);
        }
        let at = api::At { thread, eip: frame.ret };
        let entered = api::At { thread, eip: self.cpu(thread).ok_or(state("待機を終えるスレッドが無い"))?.eip };
        match pending {
            Pending::Step => {
                let reply = super::super::step::woken(loans, (&mut *self, &mut *env), entered, outcome)?;
                self.reply(env, thread, frame, reply)
            }
            Pending::Overlapped { .. } | Pending::Pipe { .. } | Pending::PipeName => {
                let reply = (self.kernel32_steps()?.waited)(&mut ctx::Ctx::new(self, env, at), pending, outcome)?;
                self.reply(env, thread, frame, reply)
            }
            Pending::Loader { resume } => {
                self.loader_waited()?;
                match resume {
                    // レジスタは待つ前のままなので、呼ばれた入口からやり直す。
                    LoaderResume::Entry => Ok(env.kernel.continue_thread(thread)?),
                    LoaderResume::EndThread(code) => {
                        let reply = self.end_cleaned(loans, env, thread, code)?;
                        self.reply(env, thread, frame, reply)
                    }
                }
            }
            Pending::Heap { heap } => {
                // レジスタは待つ前のままなので、呼ばれた入口からやり直す。
                self.heap_waited(env, heap)?;
                Ok(env.kernel.continue_thread(thread)?)
            }
            Pending::Service => {
                let reply = self.serve(loans, env, thread)?;
                self.reply(env, thread, frame, reply)
            }
            Pending::Leaf(dll) => {
                let reply = (self.leaf_waits(dll)?.woken)(loans, (&mut *self, &mut *env), entered, outcome)?;
                self.reply(env, thread, frame, reply)
            }
            Pending::Transfer { io, progress: Progress { done, report }, error, fault, settled, file: _, direction: _ } => {
                if !settled || !matches!(outcome, WaitOutcome::Signaled { .. }) {
                    return Err(state("終端していない読み書きの待機が解けた"));
                }
                env.kernel.release_io(io)?;
                self.core.transfers.remove(&io);
                if let Some(exception) = fault {
                    return self.raise(env, thread, exception);
                }
                let value = match error {
                    Some(error) => match report.refusal(error).ok_or(state("NTSTATUS の無いエラーで読み書きが終わった"))? {
                        Refusal::LastError(value) => {
                            self.set_last_error(env, thread, error)?;
                            value
                        }
                        Refusal::Status(status) => status,
                    },
                    None => report.finished(done),
                };
                self.resume(env, thread, frame, value)
            }
            Pending::Whole { io, file: _, reader, answer } => {
                let Some(answer) = answer else { return Err(state("答えの決まっていないファイル全体の読み込みの待機が解けた")) };
                if !matches!(outcome, WaitOutcome::Signaled { .. }) {
                    return Err(state("ファイル全体の読み込みの待機が合図の他で解けた"));
                }
                env.kernel.release_io(io)?;
                self.core.transfers.remove(&io);
                if reader == Whole::Library {
                    let reply = super::super::kernel32::dynamic::resumed(&mut ctx::Ctx::new(self, env, at))?;
                    return self.reply(env, thread, frame, reply);
                }
                if matches!(reader, Whole::Step | Whole::Opened(_)) {
                    let reply = step::whole::finished(loans, (&mut *self, &mut *env), entered)?;
                    return self.reply(env, thread, frame, reply);
                }
                if matches!(reader, Whole::Update | Whole::Profile)
                    && let Some(reply) = (self.kernel32_steps()?.reread)(&mut ctx::Ctx::new(self, env, at), reader, io)?
                {
                    return self.reply(env, thread, frame, reply);
                }
                if let Whole::Leaf(dll) = reader
                    && let Some(resumed) = self.leaf_reads(dll)?.resumed
                    && let Some(reply) = resumed(loans, (&mut *self, &mut *env), at, io)?
                {
                    return self.reply(env, thread, frame, reply);
                }
                self.set_last_error(env, thread, answer.error)?;
                self.resume(env, thread, frame, answer.value)
            }
        }
    }

    /// 読み書きの終端結果が確定した。ゲストから見える出力を全て書く。この後で実行統括が
    /// 結果を公開し、待機が解ける。
    ///
    /// # 契約
    /// - 拒む: 待つスレッドの無い要求、読み書きを待っていないスレッド、ホストの記憶域の失敗、32 ビットに収まらない転送量、または内容が短ければ `End`
    /// - 後: 読みなら内容をバッファへ書き (書けなければ NOACCESS で 0)、転送量 (番地へ書く形 [`Report::Counted`] だけゲストへも書く) と最後のエラーと例外を待ちに書いて、終端したと覚える。長さを変える要求が済めば道筋の長さをその長さにする @test(short_transfers_are_continued_until_the_request_is_whole)
    /// - 失敗: 変えうる env, self — バッファへ書いた後で止まる @test(an_unmappable_host_failure_stops_the_run)
    /// - 順序: ゲストから見える出力を全て書いてから終端を覚える (公開はその後で実行統括が行う) @test(a_denied_read_fails_inside_the_guest)
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, IoId, IoOutcome, &[u8]) -> Result<(), End>)]
    pub fn io_settled(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, io: IoId, outcome: IoOutcome, data: &[u8]) -> Result<(), End> {
        let thread = *self.core.transfers.get(&io).ok_or(state("待つスレッドの無い読み書きが終端した"))?;
        let process = self.core.process;
        // 待ちの欄を借りたまま枝を進めると Flux が止まるので、待ちを写してから書き、最後に一度だけ借りて置き直す。
        let entry = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?;
        let (eip, pending) = (entry.cpu.eip, entry.pending);
        if let Some((Pending::Whole { io: waited, file, reader, answer: None }, frame)) = pending {
            let at = api::At { thread, eip };
            let answer = match reader {
                Whole::Profile | Whole::Section | Whole::Update => (self.kernel32_steps()?.read)(&mut ctx::Ctx::new(self, env, at), reader, Finished { io: waited, file, outcome, data })?,
                Whole::Library => super::super::kernel32::dynamic::settled(&mut ctx::Ctx::new(self, env, at), waited, file, outcome, data)?,
                Whole::Leaf(dll) => (self.leaf_reads(dll)?.settled)(loans, (&mut *self, &mut *env), at, Finished { io: waited, file, outcome, data })?,
                Whole::Step => step::whole::settled(self, env, thread, Finished { io: waited, file, outcome, data })?,
                Whole::Opened(doing) => step::rework::settled(self, env, at, doing, Finished { io: waited, file, outcome, data })?,
                Whole::Image => self.launch_settled(env, waited, file, outcome, data)?,
            };
            let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
            entry.pending = Some((Pending::Whole { io: waited, file, reader, answer: Some(answer) }, frame));
            return Ok(());
        }
        if let Some((Pending::Overlapped { io }, _)) = pending {
            return (self.kernel32_steps()?.overlapped)(&mut ctx::Ctx::new(self, env, api::At { thread, eip }), io, outcome, data);
        }
        let Some((Pending::Transfer { io: waited, direction, file, progress: Progress { done: _, report }, error: _, fault: kept, settled: _ }, frame)) = pending else {
            return Err(state("読み書きを待っていないスレッドの要求が終端した"));
        };
        let (mut done, status) = super::super::kernel32::overlapped::ended(outcome)?;
        let failure = status.error();
        if failure.is_some() && matches!(direction, Direction::Write) && file.and_then(|key| self.core.files.get(key)).is_some_and(|open| self.own.kernel32.mappings.largest_on(open.path()).is_some()) {
            // 写像には書く要求を出すときに同じ内容を書いた (kernel32::mapping::written)。
            return Err(api::unsupported("WriteFile", crate::win::cases::Kernel32Case::MappedFileWriteFailed));
        }
        let mut error = failure;
        if let Direction::Read { buffer } = direction
            && let Some(bytes) = completed_read_prefix(data, done, failure.is_some())?
            && let Err(fault) = abi::write_bytes(process, env, buffer, bytes).or_fault()?
        {
            error = Some(WinError::of_buffer(fault, Side::Out));
        }
        // NTSTATUS の形では、ファイルの終わりより先の読み出しは STATUS_END_OF_FILE (ReadFile は 0 バイトの成功)。
        if error.is_none() && done == 0 && matches!((report, direction), (Report::Status(..), Direction::Read { .. })) {
            error = Some(WinError::HANDLE_EOF);
        }
        if error.is_some() {
            done = 0;
        }
        let told = match error {
            Some(error) => report.written_on_failure(error, matches!(direction, Direction::Read { .. })),
            None => report.written(done),
        };
        let count_written = match told {
            Some((at, bytes)) => abi::write_bytes(process, env, at, &bytes).or_fault()?,
            None => Ok(()),
        };
        let fault = count_written.err().map(|memory_fault| access_violation(eip, memory_fault));
        // 待ちは写せる値なので、書き換えた全体を置き直す。
        let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        entry.pending = Some((Pending::Transfer { io: waited, direction, file, progress: Progress { done, report }, error, fault: fault.or(kept), settled: true }, frame));
        if let Some(key) = file {
            if let Direction::Resize { len } = direction
                && error.is_none()
            {
                let now = self.core.file_time(env);
                let written = self.core.files.resize(key, crate::svc::files::Length { len, now });
                super::super::kernel32::notify::written(&mut self.core, env, written)?;
            }
            let wrote = matches!(direction, Direction::Write).then(|| self.core.file_time(env));
            self.core.files.end(key, u64::from(done), wrote, env.host);
        }
        Ok(())
    }

    /// スレッドが終了した。ゲストに見せていた領域と、スレッドごとの資源を手放す。
    ///
    /// # 契約
    /// - 拒む: 知らないスレッド、記録が無い、または資源を手放せなければ `End`
    /// - 後: 捨てたスレッドなら何もしない。そうでなければ待ちの資源 (読み書き、クリティカルセクション、mutex) を片付け、プロセスが生きていればスタック・スレッド環境・TLS・追加の欄・通知の資源を手放し、記録に終了コードを書く @test(sake::guests threadexit::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 状態を外した後で手放す途中で止まる @test(a_thread_limit_leaves_the_guest_waiting_for_nobody)
    /// - 順序: 待ちの資源を片付けてから領域を手放し、最後に記録を書く @test(sake::guests threadexit::the_default_host_matches_windows)
    pub fn thread_exited(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, code: ExitCode) -> Result<(), End> {
        if self.core.records.take_discarded(thread) {
            return Ok(());
        }
        let Some(entry) = self.core.threads.remove(&thread) else { return Err(state("知らないスレッドが終了した")) };
        if let Some((Pending::Transfer { io, file, settled, .. }, _)) = entry.pending {
            // 読み書きを待ったまま終わった。要求は kome が取消を求め、終端したら回収する。
            self.core.transfers.remove(&io);
            if let Some(key) = file
                && !settled
            {
                self.core.files.end(key, 0, None, env.host);
            }
        }
        if let Some((Pending::Whole { io, file, reader, answer }, _)) = entry.pending {
            // ファイル全体を読んだまま終わった。要求は kome が取消を求める。ファイルは、互換層が開いたものなら閉じる。
            self.core.transfers.remove(&io);
            // 写像の元のファイルはゲストのハンドルなので、要求だけを終えて閉じない。
            let ours = self.forget_reading(loans, reader, io)?;
            if answer.is_none() {
                if ours {
                    self.core.files.finish_reading(file, 0, env.host);
                } else {
                    self.core.files.end(file, 0, None, env.host);
                }
            }
        }
        if let Some((Pending::Leaf(dll), _)) = entry.pending {
            (self.leaf_waits(dll)?.forget)(loans, self, thread)?;
        }
        self.own.kernel32.critical.thread_ended(thread);
        let alive = env.kernel.process_phase(self.core.process) == Ok(ProcessPhase::Alive);
        self.own.kernel32.apcs.forget(thread);
        self.own.kernel32.waitables.thread_ended(&mut self.core.cycles, env.kernel, thread, (self.core.process, alive))?;
        let parked = self.own.kernel32.parking.forget(thread);
        self.wide_exited(env, thread, alive)?;
        super::super::kernel32::pipe::thread_exited(&mut self.own.kernel32, self.core.process, env, thread)?;
        self.deliver_packets(env)?;
        super::super::kernel32::lockex::thread_exited(&mut self.own.kernel32, &mut self.core, env, (thread, entry.pending.map(|(pending, _)| pending)), alive)?;
        if let Some((Pending::Overlapped { io }, _)) = entry.pending {
            super::super::kernel32::overlapped::abandon(self, env, io, alive)?;
        }
        if alive {
            super::super::kernel32::ports::thread_exited(&mut self.own.kernel32, self.core.process, env, thread)?;
        }
        super::super::kernel32::mutex::thread_exited(&mut self.own.kernel32, self.core.process, env, entry.id, alive)?;
        self.own.kernel32.fls.forget(thread);
        self.own.kernel32.fibers.thread_exited(thread);
        self.own.kernel32.loader.forget(thread);
        if matches!(entry.pending, Some((Pending::Loader { .. }, _))) {
            self.loader_waited()?;
        }
        self.loader_thread_exited(env, thread, alive)?;
        loans.gui().thread_exited(self, env, thread, alive)?;
        if alive {
            for ended in self.core.leaves.hooks().filter_map(|hooks| hooks.thread_ended) {
                ended(loans, (&mut *self, &mut *env), thread)?;
            }
            self.release(env, entry.stack)?;
            self.release_system_page(env, entry.teb)?;
            if let Some((block, _)) = entry.tls {
                self.release(env, block)?;
            }
            if let Some(expansion) = entry.expansion {
                self.release_system_page(env, expansion)?;
            }
            env.kernel.release_object(self.core.process, entry.io_done)?;
            if let Some(signal) = parked {
                env.kernel.release_object(self.core.process, signal)?;
            }
        }
        let code = return_words_64(code.get()).0;
        let last = self.core.records.finish(entry.id, Finish { code, now: env.host.wall().utc }).or(Err(state("スレッドの記録が無い")))?;
        self.release_exit(env, last)
    }

    /// ファイル全体の読み取り `io` を待つ状態を、頼んだ DLL `reader` の側で忘れる。
    #[flux_rs::spec(fn(&mut Self, &mut Loans, Whole, IoId) -> Result<bool, End>)]
    fn forget_reading(&mut self, loans: &mut Loans<'_>, reader: Whole, io: IoId) -> Result<bool, End> {
        Ok(match reader {
            Whole::Profile => {
                self.own.kernel32.profile_reads.remove(&io);
                self.own.kernel32.profile_writes.remove(&io);
                true
            }
            Whole::Leaf(dll) => {
                (self.leaf_reads(dll)?.forget)(loans, self, io)?;
                true
            }
            Whole::Section => {
                self.own.kernel32.section_reads.remove(&io);
                false
            }
            Whole::Library | Whole::Step => true,
            Whole::Opened(_) => false,
            Whole::Update => {
                self.own.kernel32.updates.forget(io);
                true
            }
            Whole::Image => {
                self.own.kernel32.launches.remove(&io);
                true
            }
        })
    }
}
