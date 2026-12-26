//! kernel32 の `RaiseException` と `RtlUnwind` (ntdll へ転送される関数) と、巻き戻し (RtlUnwind) の進め方。
//!
//! RaiseException は呼び出し元へ戻る所 (戻り先と引数を捨てた ESP) を CONTEXT にして例外を配る。例外の
//! アドレスは関数の本体の中。
//! RtlUnwind は行き先の登録より内側のハンドラを、巻き戻しの印 (EXCEPTION_UNWINDING、行き先が無ければ
//! EXCEPTION_EXIT_UNWIND も) を立てた記録で順に呼んで連なりから外し、行き先に着いたら EAX を ReturnValue
//! にして呼び出し元へ戻る。記録を渡されなければ STATUS_UNWIND の記録を作る。

use sake_num::{Absent, OrAbsent as _};

use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::args::{ExceptionCode, Flags, Number};
use super::context::{CONTEXT_BYTES, encode};
use super::dispatch::on_stack;
use super::*;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 例外の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "RaiseException", raise_exception),
    api!(Kernel32, "RtlUnwind", rtl_unwind),
];

/// RaiseException の例外のアドレスの、関数の入口からの位置。Windows では関数の本体の中 (RtlRaiseException
/// から戻る所) で、入口でも呼び出し元へ戻る所でもない (guest/seh.golden の raise)。入口の枠の中に置く。
pub(in crate::win::kernel32) const RAISE_SITE: u32 = 8;
const _: () = assert!(RAISE_SITE < GATE_SLOT);

/// 関数が求める配送。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// 呼び出し元へ戻る所で、この記録の例外を配る。
    Raise(RaisedRecord),
    /// 続けられない失敗として、この記録をベクタ化された例外のハンドラだけに見せてプロセスを終える。
    Fail(RaisedRecord),
    /// 呼び出し元へ戻る所で、デバッガへの文字列の例外を配る。
    Print(super::print::Printed),
    /// 巻き戻す。
    Unwind {
        /// 行き先の登録 (0 は連なりの全て)。
        target: u32,
        /// 渡された記録 (0 なら作る)。
        record: u32,
        /// 行き先に着いたときの EAX。
        value: u32,
    },
}

/// 関数が上げる例外の記録 (外から見えない形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaisedRecord(ExceptionRecord);

/// `arguments` から `count` 個の語。
#[flux_rs::spec(fn(&mut abi::Batch, u32, u32) -> Result<[u32; 15], MemFault>)]
fn read_arguments(mem: &mut abi::Batch<'_, '_>, arguments: u32, count: u32) -> Result<[u32; 15], MemFault> {
    let mut out = [0u32; 15];
    for (at, slot) in (0..count).zip(out.iter_mut()) {
        *slot = mem.read_u32(Va::new(arguments).wrapping_add(at.wrapping_mul(4)))?;
    }
    Ok(out)
}

/// `at` の例外の記録。
#[flux_rs::spec(fn(&mut abi::Batch, u32) -> Result<ExceptionRecord, MemFault>)]
fn read_record(mem: &mut abi::Batch<'_, '_>, at: u32) -> Result<ExceptionRecord, MemFault> {
    let mut bytes = [0u8; 80];
    mem.read(Va::new(at), &mut bytes)?;
    Ok(ExceptionRecord::from_bytes(&bytes))
}

/// 例外を上げる。フラグは続けられない印だけを残し、引数は 15 までにする (引数の配列が NULL なら 0 個)。
///
/// # 契約
/// - 拒む: メモリを扱えなければ `End`
/// - 後: 番号 `code`、フラグ `flags` の続けられない印、アドレスがこの関数の本体の中 (入口から RAISE_SITE)、引数が `arguments` の先頭の `count` 個 (15 まで、NULL なら無し) の記録を配る。引数を読めなければアクセス違反 @test(sake::guests seh::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (ExceptionCode, Flags, Number, Va)) -> Result<Reply, End>)]
fn raise_exception(ctx: &mut Ctx<'_, '_, Kernel32>, (code, flags, count, arguments): (ExceptionCode, Flags, Number, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    let params = if arguments.get() == 0 { 0 } else { count.0.min(MAX_PARAMS) };
    let process = ctx.process();
    let read = abi::batch(process, ctx.env(), |mem| read_arguments(mem, arguments.get(), params))?;
    let info = match read {
        Ok(info) => info,
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let record = ExceptionRecord { code: code.0, flags: flags.0 & EXCEPTION_NONCONTINUABLE, record: 0, address: at.eip.wrapping_add(RAISE_SITE), params, info };
    Ok(Reply::Seh(Request::Raise(RaisedRecord(record))))
}

/// `RaiseStatus(status)`: kernelbase.dll の関数の中で、続けられない例外を引数なしで上げる (Windows の RtlRaiseStatus)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 番号 `status`、続けられない印、引数なしの記録を、呼んだ所を例外の番地にして配る @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 例外の番号はどの値でも (記録に写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (ExceptionCode,)) -> Result<Reply, End>)]
pub(in crate::win) const fn raise_status(ctx: &mut Ctx<'_, '_, Kernel32>, (status,): (ExceptionCode,)) -> Result<Reply, End> {
    let record = ExceptionRecord::plain(status.0, EXCEPTION_NONCONTINUABLE, 0, ctx.at().eip);
    Ok(Reply::Seh(Request::Raise(RaisedRecord(record))))
}

/// `ReportFailure(status, byte)`: kernelbase.dll の関数の中で、続けられない失敗を知らせてプロセスを終える (Windows の
/// RtlRunOnceExecuteOnce が呼ぶ RtlReportFatalFailure)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 番号 `status`、続けられない印、引数 `byte` 一つの記録を、ベクタ化された例外のハンドラだけに見せて、プロセスを `status` で終える @test(sake::guests oncefatal::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号と番地はどの値でも (記録に写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (ExceptionCode, Va)) -> Result<Reply, End>)]
pub(in crate::win) const fn report_failure(ctx: &mut Ctx<'_, '_, Kernel32>, (status, byte): (ExceptionCode, Va)) -> Result<Reply, End> {
    let info = [byte.get(), 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let record = ExceptionRecord { code: status.0, flags: EXCEPTION_NONCONTINUABLE, record: 0, address: ctx.at().eip, params: 1, info };
    Ok(Reply::Seh(Request::Fail(RaisedRecord(record))))
}

/// 行き先の登録 `target` まで巻き戻し、`value` を返す。
///
/// # 契約
/// - 拒む: なし
/// - 後: 巻き戻しを求める (行き先・記録・戻す値) @test(sake::guests seh::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Number)) -> Result<Reply, End>)]
const fn rtl_unwind(_: &mut Ctx<'_, '_, Kernel32>, (target, _, record, value): (Va, Va, Va, Number)) -> Result<Reply, End> {
    Ok(Reply::Seh(Request::Unwind { target: target.get(), record: record.get(), value: value.0 }))
}

/// 巻き戻しのハンドラの答えの後に、連なりから外す登録 (衝突なら、衝突した巻き戻しが答えた登録)。
///
/// # 契約
/// - 拒む: 探し続ける・衝突以外の答えなら STATUS_INVALID_DISPOSITION
/// - 後: 探し続けるなら `current`、衝突なら `dispatcher` @test(each_disposition_leads_where_windows_goes)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
pub(super) const fn after_unwind(disposition: Disposition, current: u32, dispatcher: u32) -> Result<u32, u32> {
    match disposition {
        Disposition::ContinueSearch => Ok(current),
        Disposition::Collided => Ok(dispatcher),
        Disposition::ContinueExecution | Disposition::Nested | Disposition::Invalid => Err(STATUS_INVALID_DISPOSITION),
    }
}

impl Windows {
    /// 関数が求めた配送を始める。`frame` は関数から呼び出し元へ戻る所。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 例外と文字列の例外なら呼び出し元へ戻る所の CONTEXT で配り、続けられない失敗ならベクタ化された例外のハンドラだけに見せてプロセスを終える。巻き戻しなら、EAX を戻す値にした呼び出し元へ戻る所の CONTEXT と (無ければ作った) 記録を置き、記録に巻き戻しの印を立てて連なりの先頭から巻き戻す。渡された記録が読めなければ読み込み、書けなければ書き込みの access violation を上げる @test(sake::guests seh::the_default_host_matches_windows) @test(unwinding_with_a_read_only_record_keeps_the_runtime_whole)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    pub(in crate::win) fn seh(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, request: Request) -> Result<(), End> {
        let mut cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let sp = cpu.reg(Reg::Esp);
        cpu.set_reg(Reg::Esp, frame.esp);
        match request {
            Request::Raise(RaisedRecord(record)) => self.dispatch(env, thread, sp, record, &encode(&cpu, frame.ret)),
            Request::Fail(RaisedRecord(record)) => self.dispatch_as(env, thread, (Kind::Fatal, sp), record, &encode(&cpu, frame.ret)),
            Request::Print(printed) => self.print(env, thread, sp, printed, &encode(&cpu, frame.ret)),
            Request::Unwind { target, record, value } => {
                cpu.set_reg(Reg::Eax, value);
                let ctx = sp.wrapping_sub(CONTEXT_BYTES) & !3;
                let local = ctx.wrapping_sub(RECORD_BYTES);
                let at = local.wrapping_sub(BLOCK_BYTES);
                let rec = if record == 0 { local } else { record };
                let mut found = ExceptionRecord::plain(STATUS_UNWIND, 0, 0, frame.ret);
                if record != 0 {
                    match abi::batch(self.core.process, env, |mem| read_record(mem, rec))? {
                        Ok(given) => found = given,
                        Err(fault) => return self.raise(env, thread, access_violation(frame.ret, fault)),
                    }
                }
                found.flags |= EXCEPTION_UNWINDING;
                if target == 0 {
                    found.flags |= EXCEPTION_EXIT_UNWIND;
                }
                if record != 0 {
                    // Windows 実機は渡された記録のフラグへ巻き戻しの印を書き足す (読めて書けない記録は書き込みの
                    // access violation。guest/sehunwindro.golden)。
                    let flags = Va::new(record).wrapping_add(4);
                    if let Err(fault) = abi::write_bytes(self.core.process, env, flags, &found.flags.to_le_bytes()).or_fault()? {
                        return self.raise(env, thread, access_violation(frame.ret, fault));
                    }
                }
                let block = Block::new(Kind::Unwind, rec, ctx, target);
                let context = encode(&cpu, frame.ret);
                let local_record = found.bytes();
                let pieces: [(u32, &[u8]); 2] = [(ctx, context.as_slice()), (local, if record == 0 { local_record.as_slice() } else { &[] })];
                let written = abi::write_pieces(self.core.process, env, &pieces).or_fault()?;
                if written.is_err() {
                    return self.terminate(env, found);
                }
                self.save_block(env, at, &block, found.flags)?;
                let head = self.exception_list(env, thread)?;
                self.unwind_from(env, thread, at, block, found, head)
            }
        }
    }

    /// 登録 `reg` から巻き戻す: 行き先に着けば CONTEXT で続け、他の登録はハンドラを呼んで連なりから外す。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 行き先 (行き先が無い巻き戻しは連なりの終わり) に着けば CONTEXT で続ける (底の巻き戻しは元の例外の番号で終える)。行き先がある巻き戻しで連なりが終われば記録の番号でプロセスを終える。行き先より外の登録なら STATUS_INVALID_UNWIND_TARGET、スタックの外の登録なら STATUS_BAD_STACK を上げる。入れ子の登録と底の登録はその場で答えて外し、他はハンドラを呼ぶ @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord, u32) -> Result<(), End>)]
    pub(super) fn unwind_from(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord, start: u32) -> Result<(), End> {
        let mut block = block;
        let limits = self.stack_limits(env, thread)?;
        let mut reg = start;
        loop {
            if reg == block.target || (reg == NO_HANDLER && block.target == NO_HANDLER) {
                return match block.kind {
                    Kind::Final => self.final_arrived(env, block),
                    Kind::Guard => self.guard_arrived(env, thread, block),
                    Kind::Unwind | Kind::Exception | Kind::Called | Kind::WideText | Kind::AnsiText | Kind::Fatal => self.continue_from(env, thread, block.context),
                };
            }
            if reg == NO_HANDLER {
                return self.terminate(env, record);
            }
            if block.target != 0 && block.target < reg {
                return self.raise_nested(env, thread, at, &block, &record, STATUS_INVALID_UNWIND_TARGET);
            }
            let (limit, base) = limits;
            let found = if on_stack(reg, limit, base) { self.registration(env, reg, limits)? } else { None };
            let Some([_, handler, establisher]) = found else {
                return self.raise_nested(env, thread, at, &block, &record, STATUS_BAD_STACK);
            };
            block.current = reg;
            if handler == Self::bottom_gate() {
                // 底のハンドラ (__except の関数) は巻き戻しに探し続けると答える。
                reg = self.unlink(env, thread, reg, limits)?;
                continue;
            }
            if self.is_guard(handler) {
                // 呼び返しを抜けて外まで巻き戻す: 呼び出しを捨てて、登録を外す。
                self.abandon_guarded(thread, reg)?;
                reg = self.unlink(env, thread, reg, limits)?;
                continue;
            }
            let Some(nested) = Self::nested_of(handler) else {
                self.save_block(env, at, &block, record.flags)?;
                return self.call_handler(env, thread, at, block, handler, Nested::Unwind);
            };
            let (disposition, written) = nested.answer(record.flags, establisher);
            block.dispatcher = written.absent(Absent::Omitted, block.dispatcher);
            reg = match after_unwind(disposition, reg, block.dispatcher) {
                Ok(done) => self.unlink(env, thread, done, limits)?,
                Err(code) => return self.raise_nested(env, thread, at, &block, &record, code),
            };
        }
    }

    /// 登録 `done` を連なりから外し (先頭をその次にし)、その次を返す。
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, u32, (u32, u32)) -> Result<u32, End>)]
    fn unlink(&self, env: &mut Env<'_>, thread: ThreadId, done: u32, limits: (u32, u32)) -> Result<u32, End> {
        let next = self.registration(env, done, limits)?.map(|[next, _, _]| next).absent(Absent::NotFound, NO_HANDLER);
        self.set_exception_list(env, thread, next)?;
        Ok(next)
    }

    /// 巻き戻しのハンドラが答えた: 外す登録を決めて外し、次の登録から巻き戻し続ける。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 探し続けるなら呼んだ登録、衝突なら配送の文脈の登録を外して次から巻き戻す。他の答えは STATUS_INVALID_DISPOSITION を上げる @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord, Disposition) -> Result<(), End>)]
    pub(super) fn unwind_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord, disposition: Disposition) -> Result<(), End> {
        match after_unwind(disposition, block.current, block.dispatcher) {
            Ok(done) => {
                let limits = self.stack_limits(env, thread)?;
                let next = self.unlink(env, thread, done, limits)?;
                self.unwind_from(env, thread, at, block, record, next)
            }
            Err(code) => self.raise_nested(env, thread, at, &block, &record, code),
        }
    }
}
