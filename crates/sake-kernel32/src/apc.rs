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

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::error::WAIT_IO_COMPLETION;
use sake::win::kernel32::Kernel32;
use sake::win::Reply;
use sake::win::kernel32::apc::{Delivered, next};
use sake::win::api::{Api, api};
use sake::win::kernel32::endings::queueing;
use sake_kernel32_core::thread::calls::queueing::queue_user_apc;

/// 関数の表。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "QueueUserAPC", narrow pure(queueing) queue_user_apc),
];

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

