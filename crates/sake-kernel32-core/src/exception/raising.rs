//! 例外を起こす関数と巻き戻す関数 (`RaiseException`・`RtlUnwind`) と、kernelbase.dll の関数の中の RtlRaiseStatus・RtlReportFatalFailure。

use sake_mem::guest::Va;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::{ExceptionCode, Flags, Number};
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::requests::{raise_exception, raise_status, report_failure, rtl_unwind};
use crate::codepage::CodePage;
use crate::thread::leaving::{Departure, Leave, Turn, away};

/// 例外を起こす関数の触る所。
pub trait Raising {
    /// 呼んだプロセスのメモリとヒープ。
    fn heap(&mut self) -> &mut dyn Blocks;

    /// 呼ばれた関数の入口の番地。
    fn entry(&self) -> Va;

    /// ベクタ化された例外のハンドラがあるか。
    fn watched(&self) -> bool;

    /// プロセスの既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;
}

/// 呼んだプロセスのメモリ。
pub(super) fn guest(state: &mut dyn Raising) -> Guest<'_> {
    let heap = state.heap();
    let process = heap.process();
    Guest::new(heap, process)
}

/// `RaiseException(dwExceptionCode, dwExceptionFlags, nNumberOfArguments, lpArguments)`。
///
/// # 契約
/// - 後: [`raise_exception`] の例外を配る @test(sake::guests seh::the_default_host_matches_windows)
pub struct RaiseException;

impl Leave for RaiseException {
    type Args = (ExceptionCode, Flags, Number, Va);
    type State<'a> = &'a mut dyn Raising;

    fn leave(state: &mut dyn Raising, args: Self::Args) -> Result<Turn, Halt> {
        let entry = state.entry();
        Ok(away(Departure::Deliver(raise_exception(guest(state), entry, args)?)))
    }
}

/// `RtlUnwind(TargetFrame, TargetIp, ExceptionRecord, ReturnValue)`。
///
/// # 契約
/// - 後: [`rtl_unwind`] の巻き戻し @test(sake::guests seh::the_default_host_matches_windows)
pub struct RtlUnwind;

impl Leave for RtlUnwind {
    type Args = (Va, Va, Va, Number);
    type State<'a> = ();

    fn leave((): (), args: Self::Args) -> Result<Turn, Halt> {
        Ok(away(Departure::Deliver(rtl_unwind(args))))
    }
}

/// kernelbase.dll の関数の中の RtlRaiseStatus。
///
/// # 契約
/// - 後: [`raise_status`] の例外を配る @test(sake::guests srwlock::the_default_host_matches_windows)
pub struct RaiseStatus;

impl Leave for RaiseStatus {
    type Args = (ExceptionCode,);
    type State<'a> = &'a mut dyn Raising;

    fn leave(state: &mut dyn Raising, (status,): Self::Args) -> Result<Turn, Halt> {
        Ok(away(Departure::Deliver(raise_status(state.entry(), status))))
    }
}

/// kernelbase.dll の関数の中の RtlReportFatalFailure。
///
/// # 契約
/// - 後: [`report_failure`] の失敗を知らせる @test(sake::guests oncefatal::the_default_host_matches_windows)
pub struct ReportFailure;

impl Leave for ReportFailure {
    type Args = (ExceptionCode, Va);
    type State<'a> = &'a mut dyn Raising;

    fn leave(state: &mut dyn Raising, args: Self::Args) -> Result<Turn, Halt> {
        Ok(away(Departure::Deliver(report_failure(state.entry(), args))))
    }
}
