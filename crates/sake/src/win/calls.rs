//! ゲートでの API の呼び出しと、kome からの出来事 (待機の完了、I/O、終了) の反映。

use super::*;
use crate::win::callback::After;

impl Windows {
    /// 音のサービスのスレッドを一件進める。
    ///
    /// # 契約
    /// - 前: `thread` は音のサービスのスレッド @caller
    /// - 拒む: 担当するサービスの拒むものなら `End`
    /// - 後: DirectSound のスレッドなら通知を、winmm のスレッドなら音の通知を進める
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — サービスの途中で止まる
    fn wave_service(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<Reply, End> {
        if self.dsound.services.contains_key(&thread) { dsound::notify::service(self, env, thread) } else { winmm::api::service(self, env, thread) }
    }

    /// オブジェクトの種類がインターフェイスに合うか。
    ///
    /// 種類の違うオブジェクト — 実機は検証を通して中身のゴミを読む (成功したり AV したり
    /// 規則無く、再現は不可能)。sake は決定的に E_INVALIDARG とする — ゲームは種類を
    /// 違えないので実害は無い (membad プローブの comkind 系・AGENTS.md 参照)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: インターフェイスに対応する種類なら TRUE
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn kind_matches(&self, interface: usize, ddraw_kind: Option<&crate::win::ddraw::Kind>) -> bool {
        use crate::win::ddraw::Kind;
        let interface_name = com::INTERFACES.get(interface).map(|entry| entry.name).unwrap_or("");
        match ddraw_kind {
            Some(kind) => {
                let device_family = matches!(kind, Kind::Device(_) | Kind::Legacy { .. } | Kind::LegacyVersioned { .. });
                match interface_name {
                    "IDirectDrawSurface7" | "IDirectDrawSurface" => matches!(kind, Kind::Surface(_)),
                    "IDirectDrawPalette" => matches!(kind, Kind::Palette(_)),
                    "IDirectDrawClipper" => matches!(kind, Kind::Clipper(_)),
                    "IDirect3DDevice7" => matches!(kind, Kind::Device7(_)),
                    "IDirect3DVertexBuffer7" => matches!(kind, Kind::VertexBuffer7(_)),
                    "IDirect3D7" => matches!(kind, Kind::D3d7 { .. }),
                    _ => device_family,
                }
            }
            None => {
                // DirectSound のオブジェクト — DirectSound のインターフェイスだけ通す
                com::INTERFACES.get(interface).is_some_and(|entry| entry.module == "dsound")
            }
        }
    }

    /// 実行器が境界の `addr` で止まった。関数を処理するか、スレッドを終わらせる。
    ///
    /// # 契約
    /// - 前: `thread` は境界の入口 `addr` で止まったスレッド @caller
    /// - 拒む: スレッドの状態が無い、無い import の入口、表に無い入口、または関数の処理・戻し・例外を扱えなければ `End`
    /// - 後: 入口でない番地なら access violation。スレッドの戻り先なら (最初のスレッドは ExitProcess と同じに) スレッドを終える。知らせの入口なら知らせる関数を呼ぶ。呼び戻しの戻り先なら続きを扱う。関数なら引数を読んで処理し、その答えを反映する @test(sake::threadexit threadexit::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 関数の処理の途中で止まる。止めた実行は再開しない @test(an_unmappable_host_failure_stops_the_run)
    /// - 順序: 引数を読んでから関数を処理し、その答えを反映する @test(a_built_program_calls_functions_in_order)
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
            return self.raise(env, thread, violation(addr, addr, Touch::Execute));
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
            GateTarget::ExceptionReturn => return self.exception_returned(env, thread, addr),
            GateTarget::NestedException => return self.nested_called(env, thread, addr, seh::Nested::Exception),
            GateTarget::NestedUnwind => return self.nested_called(env, thread, addr, seh::Nested::Unwind),
            GateTarget::BottomHandler => return self.bottom_called(env, thread, addr),
            GateTarget::WaveService => {
                // 戻る所の無いスレッド。待ちが解けたらまた入口から処理する。
                let frame = Frame { ret: addr, esp: cpu.reg(Reg::Esp) };
                let reply = self.wave_service(env, thread)?;
                return self.reply(env, thread, frame, reply);
            }
            GateTarget::TimerService => {
                let frame = Frame { ret: addr, esp: cpu.reg(Reg::Esp) };
                let reply = winmm::timer::service(self, env, thread)?;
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
        let count = usize::from(spec.args);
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
        // COM の方法 (IUnknown の三件を除く) は this をオブジェクトの表と照合する —
        // 登録の無いポインタは読み書きに関わらず E_INVALIDARG (membad プローブの
        // comwild/comsurf/comsig 系。シグネチャの合った計測で Compact・CreatePalette・
        // IsLost・AddAttachedSurface・GetDisplayMode・GetCaps の全てが一致)。
        // IUnknown の三件は実装の内側で検証するので除く。
        if let GateTarget::Method(interface, slot) = target
            && slot > 2
            && count > 0
            // ole32・oleaut32 の実装は検証しない — 実機はオブジェクトのメモリを直接読み、
            // 登録の無い this は access violation となる (membad プローブの istream.null/zeros)。
            && !matches!(com::INTERFACES.get(interface).map(|entry| entry.module).unwrap_or(""), "ole32" | "oleaut32")
        {
            let this = args[0];
            // 照合は DLL ごとではなく COM の全域 — DirectSound のオブジェクトを
            // DirectDraw の方法に渡しても検証は通り、中身のゴミとして進む
            // (membad プローブの comkind.islost_ds は DDERR_SURFACELOST を返した)。
            let _ = com::INTERFACES.get(interface).map(|entry| entry.module);
            let ddraw_kind = self.ddraw.objects.get(&this).map(|object| &object.kind);
            let in_dsound = self.dsound.objects.contains_key(&this);
            // 種類の違うオブジェクトでも IsLost は実機が中身のゴミとして読み進め、GetDisplayMode は
            // 本体の欄を辿って潰れる (membad プローブの comkind.islost_dd/ds・getdm_surf) — 通す。
            // BltFast は this を確かめずに内部を読むので、登録の無い this も通して潰す
            // (comsurf.s07_null)。他の方法は測っていないので拒む。
            let interface_name = com::INTERFACES.get(interface).map(|entry| entry.name).unwrap_or("");
            let surface_interface = matches!(interface_name, "IDirectDrawSurface7" | "IDirectDrawSurface");
            let pass_garbage = (surface_interface && matches!(slot, 7 | 24))
                || (interface_name == "IDirectDraw7" && slot == 12);
            let pass_unknown = surface_interface && slot == 7;
            let known = ddraw_kind.is_some() || in_dsound;
            if !known && !pass_unknown {
                const E_INVALIDARG: u32 = 0x80070057;
                return self.reply(env, thread, frame, Reply::Return(E_INVALIDARG));
            }
            if !pass_garbage && !self.kind_matches(interface, ddraw_kind) {
                const E_INVALIDARG: u32 = 0x80070057;
                return self.reply(env, thread, frame, Reply::Return(E_INVALIDARG));
            }
        }
        let call = api::Call { thread, eip: addr, args: args.get(..count).ok_or(state("引数の数"))? };
        if spec.module == "user32" {
            self.user.metrics.saw(spec.name);
        }
        let reply = (spec.call.0)(self, env, &call)?;
        self.reply(env, thread, frame, reply)
    }

    /// 関数から `value` を返して、スレッドを実行待ちへ戻す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられなければ `End`
    /// - 後: EAX を `value`、ESP と EIP を枠 `frame` にして、スレッドを実行待ちへ戻す
    /// - 変える: env, self.threads
    /// - 失敗: 変えうる self.threads — レジスタを書いた後でスレッドを続けられずに止まる
    pub(super) fn resume(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, value: u32) -> Result<(), End> {
        let cpu = &mut self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        cpu.set_reg(Reg::Eax, value);
        cpu.set_reg(Reg::Esp, frame.esp);
        cpu.eip = frame.ret;
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// 登録してあった待機の結果が確定した。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドの状態が無い、待っていない、待ちの種類と結果が合わない、または続きを扱えなければ `End`
    /// - 後: 待ちの種類ごとに結果を扱い (待機の値、mutex、クリティカルセクション、音、メッセージ、読み書きの結果と最後のエラー)、関数から戻す @test(sake::mutex mutex::the_default_host_matches_windows) @test(sake::critsec critsec::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 待ちを取り出した後で止まる @test(an_unmappable_host_failure_stops_the_run)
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
                let reply = self.wave_service(env, thread)?;
                self.reply(env, thread, frame, reply)
            }
            Pending::Timer => {
                let reply = winmm::timer::service(self, env, thread)?;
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
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 待つスレッドの無い要求、読み書きを待っていないスレッド、ホストの記憶域の失敗、32 ビットに収まらない転送量、または内容が短ければ `End`
    /// - 後: 読みなら内容をバッファへ書き (書けなければ NOACCESS で 0)、転送量と最後のエラーと例外を待ちに書いて、終端したと覚える @test(short_transfers_are_continued_until_the_request_is_whole)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — バッファへ書いた後で止まる @test(an_unmappable_host_failure_stops_the_run)
    /// - 順序: ゲストから見える出力を全て書いてから終端を覚える (公開はその後で実行統括が行う) @test(a_denied_read_fails_inside_the_guest)
    pub fn io_settled(&mut self, env: &mut Env<'_>, io: IoId, outcome: IoOutcome, data: &[u8]) -> Result<(), End> {
        let thread = *self.transfers.get(&io).ok_or(state("待つスレッドの無い読み書きが終端した"))?;
        let process = self.process;
        // 待ちの欄を借りたまま枝を進めると Flux が止まるので、待ちを写してから書き、最後に一度だけ借りて置き直す。
        let entry = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?;
        let (eip, pending) = (entry.cpu.eip, entry.pending);
        let Some((Pending::Transfer { io: waited, direction, file, count, error: _, fault: kept, settled: _ }, frame)) = pending else {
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
                    | StorageError::NotEmpty
                    | StorageError::NotDirectory
                    | StorageError::Failed),
                ) => return Err(End::Host(other)),
                None => return Err(state("記憶域が出していない失敗の番号")),
            },
        };
        let mut done = u32::try_from(transferred).map_err(|_| state("32 ビットに収まらない転送量"))?;
        let mut error = failure;
        if let Direction::Read { buffer } = direction
            && failure.is_none()
        {
            let bytes = data.get(..crate::guest::host_len(done)).ok_or(state("転送量より短い内容"))?;
            if env.mem(process, |memory| memory.write(buffer, bytes))?.is_err() {
                error = Some(WinError::NOACCESS);
            }
        }
        if error.is_some() {
            done = 0;
        }
        let count_written = env.mem(process, |memory| memory.write_u32(count, done))?;
        let fault = count_written.err().map(|memory_fault| access_violation(eip, memory_fault));
        // 待ちは写せる値なので、書き換えた全体を置き直す。
        let entry = self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        entry.pending = Some((Pending::Transfer { io: waited, direction, file, count, error, fault: fault.or(kept), settled: true }, frame));
        if let Some(key) = file {
            self.files.end(key, u64::from(done), matches!(direction, Direction::Write), env.host);
        }
        Ok(())
    }

    /// スレッドが終了した。ゲストに見せていた領域と、スレッドごとの資源を手放す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 知らないスレッド、記録が無い、または資源を手放せなければ `End`
    /// - 後: 捨てたスレッドなら何もしない。そうでなければ待ちの資源 (読み書き、クリティカルセクション、mutex) を片付け、プロセスが生きていればスタック・スレッド環境・TLS・追加の欄・通知の資源を手放し、記録に終了コードを書く @test(sake::threadexit threadexit::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 状態を外した後で手放す途中で止まる @test(a_thread_limit_leaves_the_guest_waiting_for_nobody)
    /// - 順序: 待ちの資源を片付けてから領域を手放し、最後に記録を書く @test(sake::threadexit threadexit::the_default_host_matches_windows)
    pub fn thread_exited(&mut self, env: &mut Env<'_>, thread: ThreadId, code: ExitCode) -> Result<(), End> {
        if self.records.take_discarded(thread) {
            return Ok(());
        }
        let Some(entry) = self.threads.remove(&thread) else { return Err(state("知らないスレッドが終了した")) };
        if let Some((Pending::Transfer { io, file, settled, .. }, _)) = entry.pending {
            // 読み書きを待ったまま終わった。要求は kome が取消を求め、終端したら回収する。
            self.transfers.remove(&io);
            if let Some(key) = file
                && !settled
            {
                self.files.end(key, 0, false, env.host);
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
        let (queue, props) = self.user.thread_exited(thread);
        super::user::atoms::release_props(self, &props);
        if alive {
            if let Some(queue) = queue {
                env.kernel.release_object(self.process, queue.wake)?;
            }
            self.release(env, entry.stack)?;
            self.unmap(env, entry.teb, PAGE)?;
            if let Some((block, _)) = entry.tls {
                self.release(env, block)?;
            }
            if let Some(expansion) = entry.expansion {
                self.unmap(env, expansion, PAGE)?;
            }
            env.kernel.release_object(self.process, entry.io_done)?;
        }
        let code = u32::try_from(code.get() & 0xFFFF_FFFF).map_err(|_| state("終了コード"))?;
        let last = self.records.finish(entry.id, code).ok_or(state("スレッドの記録が無い"))?;
        self.release_exit(env, last)
    }

    /// 消えたスレッドの記録の終了の資源 (`last`) を、プロセスが生きていれば手放す。
    ///
    /// # 契約
    /// - 前: `last` は [`records::Records`] が記録を消したときに返した資源 @caller
    /// - 拒む: 終了の資源を手放せなければ `End`
    /// - 後: `last` があってプロセスが生きていれば、それを手放す @test(sake::threadexit threadexit::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 手放す途中で止まる
    pub(super) fn release_exit(&self, env: &mut Env<'_>, last: Option<ObjectId>) -> Result<(), End> {
        if let Some(exit) = last
            && env.kernel.process_phase(self.process) == Ok(ProcessPhase::Alive)
        {
            env.kernel.release_object(self.process, exit)?;
        }
        Ok(())
    }

    /// ホストの資源を返す: 開いたファイルを全て閉じ、閉じていない音の流れを閉じる。終わり方に
    /// 依らず、実行を終えるときに必ず通る ([`crate::run`] の `stop`)。二度目は何もしない。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 開いたファイルを全て閉じ、閉じていない音の流れを閉じる知らせを出す。二度目は何もしない @test(a_step_limit_anywhere_returns_every_host_file)
    /// - 変える: env, self.files, self.winmm, self.dsound
    pub fn release_host(&mut self, env: &mut Env<'_>) {
        self.files.close_all(env.host);
        for (target, object) in &mut self.dsound.objects {
            if let dsound::Kind::Buffer(buffer) = &mut object.kind {
                dsound::playback::close(buffer, env, *target);
            }
        }
        for (handle, wave) in &mut self.winmm.waves {
            if !wave.closed {
                wave.closed = true;
                env.outputs.push(crate::host::Output::Sound(crate::host::Sound::Close { stream: crate::host::SoundStream(*handle) }));
            }
        }
    }

    /// プロセスが終了した。ハンドルを全て閉じる。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドが残っていれば `End` (他は全て片付けた後)
    /// - 後: 終了コードを覚え、ハンドル・ホストの資源・記録・領域・転送・クリティカルセクションを全て片付ける @test(sake::process process::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 片付けた後でスレッドが残っていると分かる @test(cancelling_anywhere_returns_every_host_file)
    pub fn process_exited(&mut self, env: &mut Env<'_>, code: ExitCode) -> Result<(), End> {
        self.exit = Some(u32::try_from(code.get() & 0xFFFF_FFFF).map_err(|_| state("終了コード"))?);
        self.handles.clear();
        self.release_host(env);
        self.records.clear();
        self.allocations.clear();
        self.transfers.clear();
        self.sections.clear();
        if self.threads.is_empty() { Ok(()) } else { Err(state("スレッドを残してプロセスが終了した")) }
    }
}
