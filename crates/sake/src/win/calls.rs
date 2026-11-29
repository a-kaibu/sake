//! ゲートでの API の呼び出しと、kome からの出来事 (待機の完了、I/O、終了) の反映。

use super::*;
use crate::win::callback::After;

impl Windows {
    /// 実行器が境界の `addr` で止まった。関数を処理するか、スレッドを終わらせる。
    pub fn gate(&mut self, env: &mut Env<'_>, thread: ThreadId, addr: u32) -> Result<(), End> {
        let offset = addr.wrapping_sub(GATE_FIRST);
        let target = if offset.is_multiple_of(GATE_SLOT) {
            usize::try_from(offset / GATE_SLOT).ok().and_then(|index| self.gates.get(index)).cloned()
        } else {
            None
        };
        let cpu = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let Some(target) = target else {
            // どの入口でもないアドレスへ飛んだ。そこに命令は無い。
            return self.raise(env, thread, Exception { code: STATUS_ACCESS_VIOLATION, eip: addr, address: Some(addr) });
        };
        let spec = match target {
            GateTarget::ThreadReturn => {
                // 開始関数から戻った。最初のスレッド (実行ファイルの入口) なら、Windows と同じく
                // ExitProcess と同じに終わる。他のスレッドは、TLS があれば、終わる前に TLS の関数を
                // DLL_THREAD_DETACH で呼ぶ。
                let code = cpu.reg(Reg::Eax);
                let frame = Frame { ret: addr, esp: cpu.reg(Reg::Esp) };
                if self.threads.get(&thread).is_some_and(|entry| entry.id == MAIN_THREAD_ID) {
                    let reply = self.exit_process(env, thread, code)?;
                    return self.reply(env, thread, frame, reply);
                }
                let reply = self.end_thread(env, thread, code)?;
                return self.reply(env, thread, frame, reply);
            }
            GateTarget::Attach => {
                // スレッドの初め: 知らせる関数を順に呼び、呼び終えたら開始関数へ移る (ESP は開始関数の
                // 戻り先と引数を指したまま)。
                let (start, reason) = self.threads.get_mut(&thread).and_then(|entry| entry.attach.take()).ok_or(state("知らせの入口から始まらないスレッド"))?;
                let frame = Frame { ret: start, esp: cpu.reg(Reg::Esp) };
                let reply = self.notify(env, thread, reason, 0, After::Start)?;
                return self.reply(env, thread, frame, reply);
            }
            GateTarget::CallbackReturn => return self.callback_returned(env, thread),
            GateTarget::WaveService => {
                // 戻る所の無いスレッド。待ちが解けたらまた入口から処理する。
                let frame = Frame { ret: addr, esp: cpu.reg(Reg::Esp) };
                let reply = winmm::api::service(self, env, thread)?;
                return self.reply(env, thread, frame, reply);
            }
            GateTarget::Missing { module, symbol } => {
                return Err(End::Unsupported(Unsupported::Import { module, symbol }));
            }
            GateTarget::Api(table, index) => api::get(table, index).ok_or(state("関数の表に無い入口"))?,
            GateTarget::Method(interface, slot) => com::method(interface, slot).ok_or(state("インターフェイスの表に無い入口"))?,
        };
        let esp = Va::new(cpu.reg(Reg::Esp));
        let mut args = [0u32; api::MAX_ARGS];
        let count = usize::from(spec.args).min(api::MAX_ARGS);
        let read = env.mem(self.process, |mem| {
            let ret = mem.read_u32(esp)?;
            let mut at = esp;
            for arg in args.iter_mut().take(count) {
                at = at.wrapping_add(4);
                *arg = mem.read_u32(at)?;
            }
            Ok(ret)
        })?;
        let ret = match read {
            Ok(ret) => ret,
            Err(fault) => return self.raise(env, thread, access_violation(addr, fault)),
        };
        let frame = Frame { ret, esp: esp.wrapping_add(u32::from(spec.args).wrapping_mul(4).wrapping_add(4)).get() };
        let call = api::Call { thread, eip: addr, args: args.get(..count).ok_or(state("引数の数"))? };
        let reply = (spec.call)(self, env, &call)?;
        self.reply(env, thread, frame, reply)
    }

    /// 関数から `value` を返して、スレッドを実行待ちへ戻す。
    pub(super) fn resume(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, value: u32) -> Result<(), End> {
        let cpu = &mut self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        cpu.set_reg(Reg::Eax, value);
        cpu.set_reg(Reg::Esp, frame.esp);
        cpu.eip = frame.ret;
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// ゲストの中で例外が起きた。
    ///
    /// 例外ハンドラが一つも登録されておらず、未処理の例外の関数も置いていなければ、Windows と同じく、
    /// プロセスを例外の番号で終了させる。どちらかがあれば、その呼び出しは対応範囲に無いので実行を止める。
    pub fn raise(&mut self, env: &mut Env<'_>, thread: ThreadId, exception: Exception) -> Result<(), End> {
        if exception.address.is_some_and(|addr| (SHARED_FIRST..=SHARED_LAST).contains(&addr)) {
            return Err(End::Unsupported(Unsupported::SharedUserData(exception)));
        }
        let teb = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        let handlers = env
            .mem(self.process, |mem| mem.read_u32(teb.wrapping_add(TEB_EXCEPTION_LIST)))?
            .map_err(|_| state("スレッド環境を読めない"))?;
        if handlers != NO_HANDLER || self.top_filter != 0 {
            return Err(End::Unsupported(Unsupported::ExceptionHandler(exception)));
        }
        self.exception = Some(exception);
        env.kernel.exit_process(self.process, ExitCode::new(u64::from(exception.code)))?;
        Ok(())
    }

    /// 登録してあった待機の結果が確定した。
    pub fn wait_done(&mut self, env: &mut Env<'_>, thread: ThreadId, outcome: WaitOutcome) -> Result<(), End> {
        let waiting = self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.pending.take();
        let (pending, frame) = waiting.ok_or(state("待機していないスレッドへの待機の結果"))?;
        match pending {
            Pending::Wait => self.resume(env, thread, frame, wait_value(outcome)?),
            Pending::Mutex { key } => {
                let value = super::mutex::woken(self, thread, key, outcome)?;
                self.resume(env, thread, frame, value)
            }
            Pending::Section { cs } => {
                let at = api::At { thread, eip: frame.ret };
                let reply = super::sync::woken(self, env, at, cs, outcome)?;
                self.reply(env, thread, frame, reply)
            }
            Pending::Wave => {
                let reply = winmm::api::service(self, env, thread)?;
                self.reply(env, thread, frame, reply)
            }
            Pending::Message { msg, filter } => {
                if matches!(outcome, WaitOutcome::Interrupted) {
                    return Err(state("中断を受け付けない待機が中断された"));
                }
                let reply = user::msg::retrieve(self, env, thread, msg, filter)?;
                self.reply(env, thread, frame, reply)
            }
            Pending::Transfer { io, error, fault, settled, file: _, direction: _, count: _ } => {
                if !settled || !matches!(outcome, WaitOutcome::Signaled { .. }) {
                    return Err(state("終端していない読み書きの待機が解けた"));
                }
                env.kernel.release_io(io)?;
                self.transfers.remove(&io);
                if let Some(exception) = fault {
                    return self.raise(env, thread, exception);
                }
                match error {
                    Some(error) => {
                        self.set_last_error(env, thread, error)?;
                        self.resume(env, thread, frame, 0)
                    }
                    None => self.resume(env, thread, frame, 1),
                }
            }
        }
    }

    /// 読み書きの終端結果が確定した。ゲストから見える出力を全て書く。この後で実行統括が
    /// 結果を公開し、待機が解ける。
    pub fn io_settled(&mut self, env: &mut Env<'_>, io: IoId, outcome: IoOutcome, data: &[u8]) -> Result<(), End> {
        let thread = *self.transfers.get(&io).ok_or(state("待つスレッドの無い読み書きが終端した"))?;
        let process = self.process;
        let entry = self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        let eip = entry.cpu.eip;
        let Some((Pending::Transfer { direction, file, count, error, fault, settled, io: _ }, _)) = &mut entry.pending else {
            return Err(state("読み書きを待っていないスレッドの要求が終端した"));
        };
        let (transferred, failure) = match outcome {
            IoOutcome::Done { transferred } => (transferred, None),
            IoOutcome::Cancelled { transferred } => (transferred, Some(WinError::OPERATION_ABORTED)),
            IoOutcome::Failed { error: code, transferred } => match StorageError::from_code(code) {
                Some(StorageError::AccessDenied) => (transferred, Some(WinError::ACCESS_DENIED)),
                Some(
                    other @ (StorageError::NotFound
                    | StorageError::PathNotFound
                    | StorageError::IsDirectory
                    | StorageError::AlreadyExists
                    | StorageError::Failed),
                ) => return Err(End::Host(other)),
                None => return Err(state("記憶域が出していない失敗の番号")),
            },
        };
        let mut done = u32::try_from(transferred).map_err(|_| state("32 ビットに収まらない転送量"))?;
        *error = failure;
        if let Direction::Read { buffer } = *direction
            && failure.is_none()
        {
            let bytes = data.get(..crate::guest::host_len(done)).ok_or(state("転送量より短い内容"))?;
            let buffer_written = {
                let mut memory = Memory::new(env.kernel, process, env.backings);
                let written = memory.write(buffer, bytes);
                if let Some(broken) = memory.broken() {
                    return Err(End::Broken(Broken::Memory(broken)));
                }
                written
            };
            if buffer_written.is_err() {
                *error = Some(WinError::NOACCESS);
                done = 0;
            }
        }
        if error.is_some() {
            done = 0;
        }
        let count_written = {
            let mut memory = Memory::new(env.kernel, process, env.backings);
            let written = memory.write_u32(*count, done);
            if let Some(broken) = memory.broken() {
                return Err(End::Broken(Broken::Memory(broken)));
            }
            written
        };
        if let Err(memory_fault) = count_written {
            *fault = Some(access_violation(eip, memory_fault));
        }
        *settled = true;
        if let Some(key) = *file {
            let wrote = matches!(direction, Direction::Write);
            self.files.end(key, u64::from(done), wrote, env.storage);
        }
        Ok(())
    }

    /// スレッドが終了した。ゲストに見せていた領域と、スレッドごとの資源を手放す。
    pub fn thread_exited(&mut self, env: &mut Env<'_>, thread: ThreadId, code: ExitCode) -> Result<(), End> {
        if self.discarded.remove(&thread) {
            return Ok(());
        }
        let Some(entry) = self.threads.remove(&thread) else { return Err(state("知らないスレッドが終了した")) };
        if let Some((Pending::Transfer { io, file, settled, .. }, _)) = entry.pending {
            // 読み書きを待ったまま終わった。要求は kome が取消を求め、終端したら回収する。
            self.transfers.remove(&io);
            if let Some(key) = file
                && !settled
            {
                self.files.end(key, 0, false, env.storage);
            }
        }
        if let Some((Pending::Section { cs }, _)) = entry.pending {
            super::sync::abandon(self, cs)?;
        }
        if let Some((Pending::Mutex { key }, _)) = entry.pending {
            super::mutex::left_waiting(self, key)?;
        }
        let alive = env.kernel.process_phase(self.process) == Ok(ProcessPhase::Alive);
        super::mutex::thread_exited(self, env, entry.id, alive)?;
        let queue = self.user.thread_exited(thread);
        if alive {
            if let Some(queue) = queue {
                env.kernel.release_object(self.process, queue.wake)?;
            }
            self.unmap(env, entry.stack, entry.stack_len)?;
            self.unmap(env, entry.teb, PAGE)?;
            if let Some((block, len)) = entry.tls {
                self.unmap(env, block, len)?;
            }
            if let Some(expansion) = entry.expansion {
                self.unmap(env, expansion, PAGE)?;
            }
            env.kernel.release_object(self.process, entry.io_done)?;
        }
        let record = self.records.get_mut(&entry.id).ok_or(state("スレッドの記録が無い"))?;
        record.thread = None;
        record.code = Some(u32::try_from(code.get() & 0xFFFF_FFFF).map_err(|_| state("終了コード"))?);
        self.sweep_record(env, entry.id)
    }

    /// 終了していてハンドルも無いスレッドの記録を消す。
    pub(super) fn sweep_record(&mut self, env: &mut Env<'_>, id: u32) -> Result<(), End> {
        let finished = self.records.get(&id).is_some_and(|record| record.thread.is_none() && record.handles == 0);
        if finished
            && let Some(record) = self.records.remove(&id)
            && env.kernel.process_phase(self.process) == Ok(ProcessPhase::Alive)
        {
            env.kernel.release_object(self.process, record.exit)?;
        }
        Ok(())
    }

    /// ホストの資源を返す: 開いたファイルを全て閉じ、閉じていない音の流れを閉じる。終わり方に
    /// 依らず、実行を終えるときに必ず通る ([`crate::run`] の `stop`)。二度目は何もしない。
    pub fn release_host(&mut self, env: &mut Env<'_>) {
        self.files.close_all(env.storage);
        for (handle, wave) in &mut self.winmm.waves {
            if !wave.closed {
                wave.closed = true;
                env.outputs.push(crate::host::Output::Sound(crate::host::Sound::Close { stream: crate::host::SoundStream(*handle) }));
            }
        }
    }

    /// プロセスが終了した。ハンドルを全て閉じる。
    pub fn process_exited(&mut self, env: &mut Env<'_>, code: ExitCode) -> Result<(), End> {
        self.exit = Some(u32::try_from(code.get() & 0xFFFF_FFFF).map_err(|_| state("終了コード"))?);
        self.handles.clear();
        self.release_host(env);
        self.records.clear();
        self.regions.clear();
        self.transfers.clear();
        self.sections.clear();
        if self.threads.is_empty() { Ok(()) } else { Err(state("スレッドを残してプロセスが終了した")) }
    }
}
