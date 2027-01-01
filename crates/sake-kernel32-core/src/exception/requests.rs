//! 関数が求める配送: RaiseException・RtlUnwind と、kernelbase.dll の関数の中で起こす例外。
//!
//! RaiseException は呼び出し元へ戻る所 (戻り先と引数を捨てた ESP) を CONTEXT にして例外を配る。例外の
//! アドレスは関数の本体の中。
//! RtlUnwind は巻き戻しの印 (EXCEPTION_UNWINDING、行き先が無ければ EXCEPTION_EXIT_UNWIND も) を立てた記録で
//! 巻き戻し、行き先に着いたら EAX を ReturnValue にして呼び出し元へ戻る。記録を渡されなければ STATUS_UNWIND の記録を作る。

use sake_cpu::Reg;
use sake_mem::guest::Va;
use sake_winapi::args::{ExceptionCode, Flags, Number};
use sake_winapi::exception::access_violation;
use sake_winapi::guest::{Guest, OrFault as _};
use sake_winapi::step::Halt;

use super::block::{Block, Kind};
use super::context::encode;
use super::dispatch::{Delivery, SIZES, begin};
use super::print::{Printed, print};
use super::record::{EXCEPTION_EXIT_UNWIND, EXCEPTION_NONCONTINUABLE, EXCEPTION_UNWINDING, ExceptionRecord, MAX_PARAMS, STATUS_UNWIND};
use super::thread::{Back, Delivering, Outcome, exception_list, guest, placed};
use crate::memory::regions::{At, Indexed};
use crate::thread::frames::{Frames, Select};

/// RaiseException の例外のアドレスの、関数の入口からの位置。Windows では関数の本体の中 (RtlRaiseException
/// から戻る所) で、入口でも呼び出し元へ戻る所でもない (guest/seh.golden の raise)。入口の枠の中に置く。
pub const RAISE_SITE: u32 = 8;

/// 関数が求める配送。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// 呼び出し元へ戻る所で、この記録の例外を配る。
    Raise(RaisedRecord),
    /// 続けられない失敗として、この記録をベクタ化された例外のハンドラだけに見せてプロセスを終える。
    Fail(RaisedRecord),
    /// 呼び出し元へ戻る所で、デバッガへの文字列の例外を配る。
    Print(Printed),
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

/// 入口が `entry` の `RaiseException` が上げる例外。フラグは続けられない印だけを残し、引数は 15 までにする (引数の配列が NULL なら 0 個)。
///
/// # 契約
/// - 後: 番号 `code`、フラグ `flags` の続けられない印、アドレスが関数の本体の中 (入口から [`RAISE_SITE`])、引数が `arguments` の先頭の `count` 個 (15 まで、NULL なら無し) の記録 @test(sake::guests seh::the_default_host_matches_windows) @test(a_raised_record_keeps_its_arguments)
///
/// # Errors
///
/// 引数を読めなければ `Fault`。
pub fn raise_exception(mut guest: Guest<'_>, entry: Va, (code, flags, count, arguments): (ExceptionCode, Flags, Number, Va)) -> Result<Request, Halt> {
    let params = if arguments.get() == 0 { 0 } else { count.0.min(MAX_PARAMS) };
    let mut info = [0; 15];
    for (index, slot) in (0..params).zip(info.iter_mut()) {
        let [word] = guest.words(Va::new(Indexed { base: arguments.get(), index }.address()))?;
        *slot = word;
    }
    let flags = Select { flags: flags.0, keep: EXCEPTION_NONCONTINUABLE, set: 0 }.apply();
    let address = At { base: entry.get(), offset: RAISE_SITE }.address();
    Ok(Request::Raise(RaisedRecord(ExceptionRecord { code: code.0, flags, record: 0, address, params, info })))
}

/// `RaiseStatus(status)`: kernelbase.dll の関数の中で、続けられない例外を引数なしで上げる (Windows の RtlRaiseStatus)。
///
/// # 契約
/// - 後: 番号 `status`、続けられない印、引数なしの記録を、呼んだ所 `site` を例外の番地にして配る @test(sake::guests srwlock::the_default_host_matches_windows) @test(a_raised_record_keeps_its_arguments)
#[must_use]
pub const fn raise_status(site: Va, status: ExceptionCode) -> Request {
    Request::Raise(RaisedRecord(ExceptionRecord::plain(status.0, EXCEPTION_NONCONTINUABLE, 0, site.get())))
}

/// `ReportFailure(status, byte)`: kernelbase.dll の関数の中で、続けられない失敗を知らせてプロセスを終える (Windows の
/// RtlRunOnceExecuteOnce が呼ぶ RtlReportFatalFailure)。
///
/// # 契約
/// - 後: 番号 `status`、続けられない印、引数 `byte` 一つの記録を、ベクタ化された例外のハンドラだけに見せて、プロセスを `status` で終える @test(sake::guests oncefatal::the_default_host_matches_windows) @test(a_raised_record_keeps_its_arguments)
#[must_use]
pub const fn report_failure(site: Va, (status, byte): (ExceptionCode, Va)) -> Request {
    let mut record = ExceptionRecord::plain(status.0, EXCEPTION_NONCONTINUABLE, 0, site.get());
    record.params = 1;
    record.info = [byte.get(), 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    Request::Fail(RaisedRecord(record))
}

/// `RtlUnwind(TargetFrame, TargetIp, ExceptionRecord, ReturnValue)` の求め。TargetIp は x86 の Windows も使わない。
///
/// # 契約
/// - 後: 行き先・記録・戻す値の巻き戻し @test(sake::guests seh::the_default_host_matches_windows) @test(an_unwind_visits_the_chain_up_to_its_target)
#[must_use]
pub const fn rtl_unwind((target, _, record, value): (Va, Va, Va, Number)) -> Request {
    Request::Unwind { target: target.get(), record: record.get(), value: value.0 }
}

/// 関数が求めた配送を始める。`back` は関数から呼び出し元へ戻る所。
///
/// # 契約
/// - 後: 例外と文字列の例外なら呼び出し元へ戻る所の CONTEXT で配り、続けられない失敗ならベクタ化された例外のハンドラだけに見せてプロセスを終える。巻き戻しなら [`unwind`] @test(sake::guests seh::the_default_host_matches_windows)
///
/// # Errors
///
/// スレッドの状態かスレッド環境に触れない内部の障害。
pub fn requested(state: &mut dyn Delivering, back: Back, request: Request) -> Result<Outcome, Halt> {
    let mut cpu = *state.cpu()?;
    let sp = cpu.reg(Reg::Esp);
    cpu.set_reg(Reg::Esp, back.esp);
    match request {
        Request::Raise(RaisedRecord(record)) => begin(state, (Kind::Exception, sp), record, &encode(&cpu, back.ret)),
        Request::Fail(RaisedRecord(record)) => begin(state, (Kind::Fatal, sp), record, &encode(&cpu, back.ret)),
        Request::Print(printed) => print(state, sp, printed, &encode(&cpu, back.ret)),
        Request::Unwind { target, record, value } => {
            cpu.set_reg(Reg::Eax, value);
            unwind(state, (sp, back.ret), Asked { target, record }, &encode(&cpu, back.ret))
        }
    }
}

/// 頼まれた巻き戻し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asked {
    /// 行き先の登録 (0 は連なりの全て)。
    target: u32,
    /// 渡された記録 (0 なら作る)。
    record: u32,
}

/// ESP `sp` の下に、行き先で続ける CONTEXT `context` と (無ければ作った) 記録を置き、記録に巻き戻しの印を立てて連なりの先頭から巻き戻す。
///
/// # 契約
/// - 後: 渡された記録が読めなければ読み込み、書けなければ書き込みの access violation を、呼び出し元 `ret` で上げる。置けなければ記録の番号でプロセスを終える @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunwindro::the_default_host_matches_windows) @test(an_unwind_visits_the_chain_up_to_its_target)
fn unwind(state: &mut dyn Delivering, (sp, ret): (u32, u32), asked: Asked, context: &[u8; 716]) -> Result<Outcome, Halt> {
    let Frames { context: ctx, record: local, block: at } = SIZES.below(sp);
    let given = asked.record != 0;
    let mut record = ExceptionRecord::plain(STATUS_UNWIND, 0, 0, ret);
    if given {
        match guest(state).read::<80>(Va::new(asked.record)).or_fault()? {
            Ok(bytes) => record = ExceptionRecord::from_bytes(&bytes),
            Err(fault) => return Ok(Outcome::Raise(access_violation(ret, fault))),
        }
    }
    record.flags |= EXCEPTION_UNWINDING;
    if asked.target == 0 {
        record.flags |= EXCEPTION_EXIT_UNWIND;
    }
    if given {
        // Windows 実機は渡された記録のフラグへ巻き戻しの印を書き足す (読めて書けない記録は書き込みの
        // access violation。guest/sehunwindro.golden)。
        let flags = Va::new(asked.record).wrapping_add(4);
        if let Err(fault) = guest(state).write_words(flags, &[record.flags]).or_fault()? {
            return Ok(Outcome::Raise(access_violation(ret, fault)));
        }
    }
    let bytes = record.bytes();
    let block = Block::new(Kind::Unwind, if given { asked.record } else { local }, ctx, asked.target);
    let unwinding = Delivery { at, block, record };
    if !placed(state, &[(ctx, context.as_slice()), (local, if given { &[] } else { bytes.as_slice() })])? {
        return Ok(unwinding.ended());
    }
    unwinding.save(state)?;
    let head = exception_list(state)?;
    unwinding.unwind_from(state, head)
}
