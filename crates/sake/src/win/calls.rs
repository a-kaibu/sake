//! ゲートでの API の呼び出しと、kome からの出来事 (待機の完了、I/O、終了) の反映。

use crate::win::error::Side;
use crate::win::report::{Progress, Refusal, Report};
use crate::win::abi::{self, Guest};
use super::*;
use crate::win::callback::After;
use crate::win::leaf::{Finished, Loans};

#[cfg(kani)]
mod proofs;

/// 読み出しの終端から、ゲストに渡せるバイト列を取り出す。
fn completed_read_prefix(data: &[u8], done: u32, failed: bool) -> Result<Option<&[u8]>, End> {
    if failed {
        return Ok(None);
    }
    data.get(..crate::guest::host_len(done)).map(Some).ok_or(state("転送量より短い内容"))
}

/// RDTSC の刻みの周波数 (1 GHz)。実機の周波数は CPU ごとに違い、ゲームは時計と比べて測る (BGI は 1 秒の
/// timeGetTime の間の差を 1000000 で割って MHz にする) ので、決まった値を名乗る。
pub const TIME_STAMP_HZ: u64 = 1_000_000_000;

/// 時刻 `now` の RDTSC の値。
///
/// # 契約
/// - 後: kome の時刻のナノ秒 ([`TIME_STAMP_HZ`] が 1 GHz なので刻みの数と同じ。時刻とともに減らない) @kani(time_stamp_follows_the_clock) @test(sake::guests rdtsc::the_default_host_matches_windows)
///
/// 篩型で絞らない: kome の時刻はホストが進め、u64 のナノ秒の全ての値をとる
#[must_use]
pub const fn time_stamp_count(now: kome::Instant) -> u64 {
    now.nanos().saturating_mul(TIME_STAMP_HZ / 1_000_000_000)
}

/// x86 の 64 ビット整数を戻す二語 (EAX、EDX の順)。
pub(super) const fn return_words_64(value: u64) -> (u32, u32) {
    let [b0, b1, b2, b3, b4, b5, b6, b7] = value.to_le_bytes();
    (u32::from_le_bytes([b0, b1, b2, b3]), u32::from_le_bytes([b4, b5, b6, b7]))
}

/// 一つの呼び出しで 32 ビットのスタックから読む語の数の上限: 戻り先と、引数ごとに二語のスロット。
const FRAME_WORDS: usize = api::MAX_ARGS * 2 + 1;

impl Windows {
    /// 葉の DLL の裏のスレッド (音の通知・時計) を一件進める。
    pub(in crate::win) fn serve(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId) -> Result<Reply, End> {
        for serve in self.core.leaves.hooks().filter_map(|hooks| hooks.serve) {
            if let Some(reply) = serve(loans, (&mut *self, &mut *env), thread)? {
                return Ok(reply);
            }
        }
        Err(state("どの葉の DLL のものでもない裏のスレッド"))
    }

    /// 実行器が境界の `addr` で止まった。関数を処理するか、スレッドを終わらせる。
    ///
    /// # 契約
    /// - 前: `thread` は境界の入口 `addr` で止まったスレッド @caller
    /// - 拒む: スレッドの状態が無い、無い import の入口、表に無い入口、または関数の処理・戻し・例外を扱えなければ `End`
    /// - 後: 入口でない番地なら access violation。スレッドの戻り先なら [`Windows::end_thread`]。知らせの入口なら知らせる関数を呼ぶ。呼び戻しの戻り先なら続きを扱う。関数なら引数を読んで処理し、その答えを反映する @test(sake::guests threadexit::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 関数の処理の途中で止まる。止めた実行は再開しない @test(an_unmappable_host_failure_stops_the_run)
    /// - 順序: 引数を読んでから関数を処理し、その答えを反映する @test(a_built_program_calls_functions_in_order)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub fn gate(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, addr: u32) -> Result<(), End> {
        let target = self.target_at(addr).cloned();
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let Some(target) = target else {
            // どの入口でもないアドレスへ飛んだ。そこに命令は無い。
            return self.raise(env, thread, violation(addr, addr, Touch::Execute));
        };
        let spec = match target {
            GateTarget::ThreadReturn => {
                // 開始関数から戻った。最初のスレッド (実行ファイルの入口) も他のスレッドと同じで、残りの
                // スレッドがあればそのスレッドだけが終わる (guest/entryret.golden)。
                let code = cpu.reg(Reg::Eax);
                let frame = Frame { ret: addr, esp: cpu.reg(Reg::Esp) };
                let reply = self.end_thread(loans, env, thread, code)?;
                return self.reply(env, thread, frame, reply);
            }
            GateTarget::Attach => {
                // スレッドの初め: 知らせる関数を順に呼び、呼び終えたら開始関数へ移る (ESP は開始関数の
                // 戻り先と引数を指したまま)。
                if let Some(reply) = self.loader_enter(env, thread, LoaderResume::Entry)? {
                    return self.reply(env, thread, Frame { ret: addr, esp: cpu.reg(Reg::Esp) }, reply);
                }
                let (start, reason) = self.core.threads.get_mut(&thread).and_then(|entry| entry.attach.take()).ok_or(state("知らせの入口から始まらないスレッド"))?;
                let frame = Frame { ret: start, esp: cpu.reg(Reg::Esp) };
                let reply = self.notify(loans, env, thread, (reason, 0, After::Start))?;
                return self.reply(env, thread, frame, reply);
            }
            GateTarget::CallbackReturn => return self.callback_returned(loans, env, thread),
            GateTarget::ExceptionReturn => return self.exception_returned(env, thread, addr),
            GateTarget::NestedException => return self.nested_called(env, thread, addr, kernel32::seh::Nested::Exception),
            GateTarget::NestedUnwind => return self.nested_called(env, thread, addr, kernel32::seh::Nested::Unwind),
            GateTarget::BottomHandler => return self.bottom_called(env, thread, addr),
            GateTarget::GuardHandler => return self.guard_called(env, thread, addr),
            GateTarget::WaveService | GateTarget::TimerService => {
                // 戻る所の無いスレッド。待ちが解けたらまた入口から処理する。
                let frame = Frame { ret: addr, esp: cpu.reg(Reg::Esp) };
                let reply = self.serve(loans, env, thread)?;
                return self.reply(env, thread, frame, reply);
            }
            GateTarget::Segmented => return self.resume16(env, thread, cpu.reg(Reg::Eax)),
            GateTarget::Procedure(procedure) => return self.procedure16(env, thread, procedure),
            GateTarget::WideReturn => return self.resume_wide(env, thread),
            GateTarget::Wide(_) | GateTarget::PortableImport(_) | GateTarget::Unwinder(_) => return self.raise(env, thread, violation(addr, addr, Touch::Execute)),
            GateTarget::Missing { module, symbol } => {
                return Err(End::Unsupported(Unsupported::Import { module, symbol }));
            }
            GateTarget::Api(spec) => (spec, api::Form::Stdcall),
            GateTarget::PortableFrame(spec) => {
                // 答えは EDX:EAX で x64 へ返すので、EAX だけを書く戻り方でも上の半分が 0 になる。
                self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.set_reg(Reg::Edx, 0);
                (spec, api::Form::Slots)
            }
            GateTarget::Method(interface, slot) => (interface.method(slot).ok_or(state("インターフェイスの表に無い入口"))?, api::Form::Stdcall),
        };
        let (spec, form) = spec;
        let esp = Va::new(cpu.reg(Reg::Esp));
        let pushed = form.words(spec.args);
        let count = usize::from(pushed);
        // 戻り先と引数を一度に読む。
        let mut words = [[0u8; 4]; FRAME_WORDS];
        let frame_words = words.get_mut(..count.saturating_add(1)).ok_or(state("引数の数"))?;
        if let Err(fault) = abi::read_into(self.core.process, env, esp, frame_words.as_flattened_mut()).or_fault()? {
            return self.raise(env, thread, access_violation(addr, fault));
        }
        let words = words.map(u32::from_le_bytes);
        let ret = words.first().copied().ok_or(state("戻り先"))?;
        let frame = Frame { ret, esp: esp.wrapping_add(u32::from(pushed).wrapping_mul(4).wrapping_add(4)).get() };
        let call = api::Call { thread, eip: addr, args: words.get(1..count.saturating_add(1)).ok_or(state("引数の数"))?, name: spec.name, form };
        self.core.deeds.join(spec.deeds);
        let reply = (spec.call.0)(loans, self, env, &call)?;
        for socket in self.core.handles.take_dropped() {
            let bells = loans.socket_dropped(self.core.process, socket);
            ring(env, &bells)?;
        }
        self.reply(env, thread, frame, reply)?;
        self.deliver_stirred(loans, env)
    }

    /// 関数から `value` を返して、スレッドを実行待ちへ戻す。
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Frame, u32) -> Result<(), End>)]
    pub(super) fn resume(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, value: u32) -> Result<(), End> {
        let cpu = &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        cpu.set_reg(Reg::Eax, value);
        cpu.set_reg(Reg::Esp, frame.esp);
        cpu.eip = frame.ret;
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// x86 の整数の戻り値を EDX:EAX に書き、スレッドを実行待ちへ戻す。
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Frame, u64) -> Result<(), End>)]
    pub(super) fn resume64(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, value: u64) -> Result<(), End> {
        let (low, high) = return_words_64(value);
        let cpu = &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        cpu.set_reg(Reg::Edx, high);
        self.resume(env, thread, frame, low)
    }

    /// 単精度の戻り値を ST(0) に積み、スレッドを実行待ちへ戻す。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられなければ `End`
    /// - 後: `bits` を FLD m32 と同じく ST(0) へ積み、ESP と EIP を枠 `frame` にして、スレッドを実行待ちへ戻す (float を返す関数は EAX を約束しない)。隠していない x87 の例外が待っていれば、FLD と同じ例外を上げる @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows) @test(sake::guests d2dmath::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 積んだ後でスレッドを続けられずに止まるか、例外を上げる途中で止まる
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Frame, u32) -> Result<(), End>)]
    pub(super) fn resume_single(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, bits: u32) -> Result<(), End> {
        let cpu = &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let loaded = sake_cpu::exec::load_single(cpu, bits);
        let (eax, eip, mxcsr) = (cpu.reg(Reg::Eax), cpu.eip, cpu.sse.mxcsr());
        match loaded {
            Ok(()) => self.resume(env, thread, frame, eax),
            Err(sake_cpu::exec::Exit::Trap(trap)) => self.raise(env, thread, crate::run::exception(eip, trap, mxcsr)?),
            Err(sake_cpu::exec::Exit::Budget | sake_cpu::exec::Exit::Gate(_) | sake_cpu::exec::Exit::Fault(_) | sake_cpu::exec::Exit::Unsupported(_) | sake_cpu::exec::Exit::TimeStamp | sake_cpu::exec::Exit::LoadSegment(_)) => Err(state("戻り値を積めない")),
        }
    }

    /// スレッド `thread` が RDTSC に当たった (CPU は命令の前の状態)。時刻の刻みの数を EDX:EAX に書いて次の命令へ進める。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられなければ `End`
    /// - 後: EDX:EAX を kome の時刻のナノ秒 ([`TIME_STAMP_HZ`] の 1 GHz で刻む数。時刻とともに減らない)、EIP を RDTSC の次 (2 バイト先) にして実行待ちへ戻す @test(sake::guests rdtsc::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — レジスタを書いた後でスレッドを続けられずに止まる @test(sake::guests rdtsc::the_default_host_matches_windows)
    pub fn time_stamp(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let frame = Frame { ret: cpu.eip.wrapping_add(2), esp: cpu.reg(Reg::Esp) };
        self.resume64(env, thread, frame, time_stamp_count(env.kernel.now()))
    }

    /// 登録してあった待機の結果が確定した。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、待っていない、待ちの種類と結果が合わない、または続きを扱えなければ `End`
    /// - 後: 待ちの種類ごとに結果を扱い (待機の値、眠りの 0、mutex、クリティカルセクション、音、メッセージ、読み書きの結果と最後のエラー)、関数から戻す @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests critsec::the_default_host_matches_windows)
    /// - 変える: env, self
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
            Pending::Wait | Pending::Sleep | Pending::Mutex { .. } | Pending::Many | Pending::Section { .. } | Pending::Park { .. } | Pending::Port { .. } | Pending::Overlapped { .. } | Pending::Pipe { .. } | Pending::PipeName | Pending::FileLock { .. } => {
                let reply = super::kernel32::wait::resumed(&mut ctx::Ctx::new(self, env, at), thread, pending, outcome)?;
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
                    let reply = super::kernel32::dynamic::resumed(&mut ctx::Ctx::new(self, env, at))?;
                    return self.reply(env, thread, frame, reply);
                }
                if reader == Whole::Update
                    && let Some(reply) = super::kernel32::resupdate::resumed(&mut ctx::Ctx::new(self, env, at), io)?
                {
                    return self.reply(env, thread, frame, reply);
                }
                if reader == Whole::Profile
                    && let Some(reply) = super::kernel32::inifile::write::resumed(&mut ctx::Ctx::new(self, env, at), io)?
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
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — バッファへ書いた後で止まる @test(an_unmappable_host_failure_stops_the_run)
    /// - 順序: ゲストから見える出力を全て書いてから終端を覚える (公開はその後で実行統括が行う) @test(a_denied_read_fails_inside_the_guest)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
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
                Whole::Profile => super::kernel32::inifile::settled(&mut ctx::Ctx::new(self, env, at), waited, file, outcome, data)?,
                Whole::Section => super::kernel32::mapping::settled(&mut ctx::Ctx::new(self, env, at), waited, file, outcome, data)?,
                Whole::Library => super::kernel32::dynamic::settled(&mut ctx::Ctx::new(self, env, at), waited, file, outcome, data)?,
                Whole::Leaf(dll) => (self.leaf_reads(dll)?.settled)(loans, (&mut *self, &mut *env), at, Finished { io: waited, file, outcome, data })?,
                Whole::Image => self.launch_settled(env, waited, file, outcome, data)?,
                Whole::Update => super::kernel32::resupdate::settled(&mut ctx::Ctx::new(self, env, at), waited, file, outcome, data)?,
            };
            let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
            entry.pending = Some((Pending::Whole { io: waited, file, reader, answer: Some(answer) }, frame));
            return Ok(());
        }
        if let Some((Pending::Overlapped { io }, _)) = pending {
            return super::kernel32::overlapped::settled(&mut ctx::Ctx::new(self, env, api::At { thread, eip }), io, outcome, data);
        }
        let Some((Pending::Transfer { io: waited, direction, file, progress: Progress { done: _, report }, error: _, fault: kept, settled: _ }, frame)) = pending else {
            return Err(state("読み書きを待っていないスレッドの要求が終端した"));
        };
        let (mut done, status) = super::kernel32::overlapped::ended(outcome)?;
        let failure = super::kernel32::overlapped::last_error(status);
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
                super::kernel32::notify::written(&mut self.core, env, written)?;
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
    /// - 変える: env, self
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
        if let Some((Pending::Section { cs }, _)) = entry.pending {
            super::kernel32::sync::abandon(&mut self.own.kernel32, cs)?;
        }
        if let Some((Pending::Mutex { key }, _)) = entry.pending {
            super::kernel32::mutex::left_waiting(&mut self.own.kernel32, key)?;
        }
        let alive = env.kernel.process_phase(self.core.process) == Ok(ProcessPhase::Alive);
        super::kernel32::waitmany::forget(&mut self.own.kernel32, thread)?;
        self.own.kernel32.apcs.forget(thread);
        self.own.kernel32.waitables.thread_ended(&mut self.core.cycles, env.kernel, thread, (self.core.process, alive))?;
        let parked = self.own.kernel32.parking.forget(thread);
        self.wide_exited(env, thread, alive)?;
        super::kernel32::pipe::thread_exited(&mut self.own.kernel32, self.core.process, env, thread)?;
        self.deliver_packets(env)?;
        super::kernel32::lockex::thread_exited(&mut self.own.kernel32, &mut self.core, env, (thread, entry.pending.map(|(pending, _)| pending)), alive)?;
        if let Some((Pending::Overlapped { io }, _)) = entry.pending {
            super::kernel32::overlapped::abandon(self, env, io, alive)?;
        }
        if alive {
            super::kernel32::ports::thread_exited(&mut self.own.kernel32, self.core.process, env, thread)?;
        }
        super::kernel32::mutex::thread_exited(&mut self.own.kernel32, self.core.process, env, entry.id, alive)?;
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
        let code = u32::try_from(code.get() & 0xFFFF_FFFF).map_err(|_| state("終了コード"))?;
        let last = self.core.records.finish(entry.id, code, env.host.wall().utc).or(Err(state("スレッドの記録が無い")))?;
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
            Whole::Library => true,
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

    /// 葉の DLL `dll` の、ファイル全体の読み込みの続き。
    fn leaf_reads(&self, dll: api::Dll) -> Result<super::leaf::Reads, End> {
        self.core.leaves.get(dll).and_then(|leaf| leaf.reads).ok_or(state("読み込みの続きの無い葉の DLL"))
    }

    /// 葉の DLL `dll` の、待ちの続き。
    fn leaf_waits(&self, dll: api::Dll) -> Result<super::leaf::Waits, End> {
        self.core.leaves.get(dll).and_then(|leaf| leaf.hooks.waits).ok_or(state("待ちの続きの無い葉の DLL"))
    }

    /// 消えたスレッドの記録の終了の資源 (`last`) を、プロセスが生きていれば手放す。
    ///
    /// # 契約
    /// - 前: `last` は [`records::Records`] が記録を消したときに返した資源 @caller
    /// - 拒む: 終了の資源を手放せなければ `End`
    /// - 後: `last` があってプロセスが生きていれば、それを手放す @test(sake::guests threadexit::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 手放す途中で止まる
    pub(super) fn release_exit(&self, env: &mut Env<'_>, last: Option<ObjectId>) -> Result<(), End> {
        if let Some(exit) = last
            && env.kernel.process_phase(self.core.process) == Ok(ProcessPhase::Alive)
        {
            env.kernel.release_object(self.core.process, exit)?;
        }
        Ok(())
    }

    /// 全てのプロセスの、ホストの資源を返す ([`Windows::release_host`])。終わり方に依らず、実行を終えるときに必ず通る
    /// ([`crate::run`] の `stop`)。休んでいるプロセスは一度ずつ動いているものと入れ替えて返す。二度目は何もしない。
    ///
    /// # 契約
    /// - 後: どのプロセスの開いたファイルも全て閉じ、閉じていない音の流れと HTML の部品を閉じる知らせを出す。動いているプロセスは元のまま @test(a_step_limit_anywhere_returns_every_host_file) @test(sake::reclaim a_child_process_left_running_returns_its_files)
    /// - 変える: env, self
    pub(crate) fn release_hosts(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>) {
        self.release_host(loans, env);
        let mut resting = std::mem::take(&mut self.procs.parked);
        for parked in resting.values_mut() {
            self.exchange(parked);
            self.release_host(loans, env);
            self.exchange(parked);
        }
        self.procs.parked = resting;
    }

    /// 動いているプロセスのホストの資源を返す: 開いたファイルを全て閉じ、閉じていない音の流れと、開いたままの HTML の部品を閉じる。
    /// 二度目は何もしない。
    ///
    /// # 契約
    /// - 後: 動いているプロセスの開いたファイルを全て閉じ、閉じていない音の流れを閉じる知らせを出す。二度目は何もしない @test(a_step_limit_anywhere_returns_every_host_file)
    /// - 変える: env, self
    fn release_host(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>) {
        self.core.files.close_all(env.host);
        for release in self.core.leaves.hooks().filter_map(|hooks| hooks.release_host) {
            release(loans, self.core.process, env);
        }
    }

    /// プロセスが終了した。ハンドルを全て閉じる。
    ///
    /// # 契約
    /// - 拒む: スレッドが残っていれば `End` (他は全て片付けた後)
    /// - 後: 終了コードを覚え、ハンドル・ホストの資源・記録・領域・転送・クリティカルセクションを全て片付ける @test(sake::guests process::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 片付けた後でスレッドが残っていると分かる @test(cancelling_anywhere_returns_every_host_file)
    pub fn process_exited(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, code: ExitCode) -> Result<(), End> {
        self.core.exit = Some(u32::try_from(code.get() & 0xFFFF_FFFF).map_err(|_| state("終了コード"))?);
        self.close_shared_at_exit(env)?;
        self.deliver_packets(env)?;
        self.core.handles.clear();
        for path in self.core.files.exit(env.host) {
            kernel32::notify::removed(&mut self.core, env, &path, kernel32::look::Kind::File)?;
        }
        self.release_host(loans, env);
        self.core.records.clear();
        self.own.kernel32.allocations.clear();
        // 読み込みの途中の写像の表はシステム全体なので、このプロセスの要求の分だけを外す。
        for io in self.core.transfers.keys() {
            self.own.kernel32.section_reads.remove(io);
        }
        self.core.transfers.clear();
        let bells = loans.forget(self.core.process);
        ring(env, &bells)?;
        self.own.kernel32.profile_reads.clear();
        self.own.kernel32.profile_writes.clear();
        self.own.kernel32.launches.clear();
        self.own.kernel32.sections.clear();
        if self.core.threads.is_empty() { Ok(()) } else { Err(state("スレッドを残してプロセスが終了した")) }
    }
}

/// 鈴 `bells` を鳴らす。
fn ring(env: &mut Env<'_>, bells: &[crate::win::leaf::Bell]) -> Result<(), End> {
    for bell in bells {
        env.kernel.signal(bell.process, bell.object, kome::SignalOp::Set(1))?;
    }
    Ok(())
}
