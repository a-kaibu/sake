//! APC (非同期の手続きの呼び出し、kernel32 の `QueueUserAPC`) と、それを受ける警告可能な待ち。
//!
//! Windows 実機 (guest/apcwait.golden) で測った規則:
//! - 積んだ手続きは、積んだスレッドが警告可能に待つときに、積んだ順に全て呼ばれ、待ちは WAIT_IO_COMPLETION (0xC0) を返す。待つ物が
//!   合図していても手続きが先で、合図は取らない (signaled)。手続きの中で積んだものも続けて呼ぶ (nested requeue)。
//! - 待つハンドルと数の誤りは手続きより先に見つかり、積んだものは残る (queue bad)。
//! - 始まっていないスレッドに積んだ手続きは、開始関数の前に呼ばれる (other resumed)。
//!
//! 警告可能な待ちは [`listen`] の返す [`Alert`] でしか始められず、[`listen`] は積まれた手続きを先に配るので、手続きを残したまま
//! 警告可能に待つことは書けない。

#[cfg(kani)]
mod proofs;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::error::{WAIT_IO_COMPLETION, WinError};
use sake::win::kernel32::{Kernel32, needs};
use sake::win::Reply;
use sake::win::kernel32::apc::{Delivered, next, Apc, stir};
use kome::ThreadId;
use sake::guest::Va;
use sake::win::args::Param;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::handles::{Handle, Object};
use crate::priority::{Aimed, aimed};

/// 関数の表。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "QueueUserAPC", queue_user_apc),
];

/// THREAD_SET_CONTEXT (手続きを積む権利)。
const SET_CONTEXT: u32 = 0x10;

/// 手続きを積むスレッド。
///
/// # 契約
/// - 拒む: 終わったスレッドは ERROR_GEN_FAILURE、権利の無いハンドルは ERROR_ACCESS_DENIED、スレッドでないか無いハンドルは ERROR_INVALID_HANDLE @kani(apc_targets_refused)
/// - 後: 動いているスレッド @test(sake::guests apcwait::the_default_host_matches_windows)
const fn live(aimed: Aimed) -> Result<ThreadId, WinError> {
    match aimed {
        Aimed::Live(target) => Ok(target),
        Aimed::Exited => Err(WinError::GEN_FAILURE),
        Aimed::Forbidden => Err(WinError::ACCESS_DENIED),
        Aimed::NotThread => Err(WinError::INVALID_HANDLE),
    }
}

/// `QueueUserAPC(手続き, スレッド, 値)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルと、[`aimed`] の拒むハンドルなら `Unsupported`。kome の失敗なら `End`
/// - 後: 疑似ハンドルか THREAD_SET_CONTEXT を持つハンドルの動いているスレッドの列に積み、最後のエラーを変えずに TRUE。スレッドが警告可能に待っていれば、待ちを解いて手続きを呼ぶ。始まっていないスレッドは開始関数の前に呼ぶ。権利が無ければ ERROR_ACCESS_DENIED、終わったスレッドは ERROR_GEN_FAILURE、スレッドでないハンドルか無いハンドルは ERROR_INVALID_HANDLE で 0 @test(sake::guests apcwait::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Handle, Param)) -> Result<Reply, End>)]
fn queue_user_apc(ctx: &mut Ctx<'_, '_, Kernel32>, (routine, thread, data): (Va, Handle, Param)) -> Result<Reply, End> {
    const API: &str = "QueueUserAPC";
    if matches!(ctx.core().handles.get(thread), Some(Object::ChildThread(_))) {
        return Err(unsupported(API, Kernel32Case::ChildThreadApc));
    }
    let target = match live(aimed(ctx, API, thread, SET_CONTEXT)?) {
        Ok(target) => target,
        Err(error) => return ctx.fail(error, FALSE),
    };
    ctx.dll_mut().apcs.push(target, Apc { routine, data: data.0, timer: None });
    needs::begin_at_gate(ctx, target)?;
    if stir(ctx.env().kernel, target)? {
        ctx.dll_mut().apcs.stirred.push(target);
    }
    Ok(Reply::Return(TRUE))
}

/// 手続きが戻った後。
///
/// # 契約
/// - 拒む: 答えを書けなければ `End`
/// - 後: 残りがあれば (呼ぶ間に積まれたものも) 次を呼ぶ。無ければ、始まるスレッドは開始関数へ移り、待ちは WAIT_IO_COMPLETION @test(sake::guests apcwait::the_default_host_matches_windows)
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, Kernel32>, delivered: Delivered) -> Result<Reply, End> {
    let thread = ctx.thread();
    if let Some(reply) = next(ctx.parts(), thread, delivered) {
        return Ok(reply);
    }
    match delivered {
        Delivered::Started => Ok(Reply::Return(0)),
        Delivered::Waited => Ok(Reply::Return(WAIT_IO_COMPLETION)),
    }
}

