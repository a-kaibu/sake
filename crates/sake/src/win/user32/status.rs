//! 列の状態 (user32 の `GetQueueStatus`)。
//!
//! Windows 実機 (808、guest/sendwait.golden の *status*) で測った:
//! - GetQueueStatus の上の 16 ビットは今列にある種類、下は前に確かめた後で入った種類で、尋ねた種類の下の印は消える。
//!   知らない旗は ERROR_INVALID_FLAGS で 0。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::changes::{QS_ALLPOSTMESSAGE, QS_KEY, QS_MOUSEBUTTON, QS_MOUSEMOVE, QS_POSTMESSAGE};
use crate::win::user32::msg::{ensure_queue_in, queue};

/// 列の状態の関数。
pub static APIS: [Api; 1] = [
    api!(User32, "GetQueueStatus", get_queue_status),
];

/// 測った種類。
const MEASURED: u32 = QS_KEY | QS_MOUSEMOVE | QS_MOUSEBUTTON | QS_POSTMESSAGE | QS_ALLPOSTMESSAGE;
/// Windows に無い種類。
const MISSING: u32 = 0xFFFF_E000;

/// 旗 `flags` を受けるか。
///
/// # 契約
/// - 拒む: 測っていない種類 (タイマ・描き直し・送られたメッセージ・ホットキー・タッチ・ポインター) は `UnmeasuredQueueStatus`
/// - 後: Windows に無い種類があれば偽、測った種類だけなら真 @kani(user_queue_status_flags) @test(sake::guests sendwait::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Result<bool, User32Case>)]
const fn accepted(flags: u32) -> Result<bool, User32Case> {
    if flags & MISSING != 0 {
        Ok(false)
    } else if flags & !MEASURED == 0 {
        Ok(true)
    } else {
        Err(User32Case::UnmeasuredQueueStatus)
    }
}

/// # 契約
/// - 拒む: [`accepted`] の拒むもの、列を作れない失敗
/// - 後: 知らない旗は ERROR_INVALID_FLAGS で 0。他は上の 16 ビットに今ある種類、下に新しい種類 (どちらも `flags` と重なるもの) を返し、尋ねた新しい印を消す @test(sake::guests sendwait::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_queue_status(ctx: &mut Ctx<'_, '_, User>, (flags,): (u32,)) -> Result<Reply, End> {
    if !accepted(flags).map_err(|case| unsupported("GetQueueStatus", case))? {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    }
    let thread = ctx.thread();
    ensure_queue_in(ctx, thread)?;
    let queue = queue(ctx.dll_mut(), thread)?;
    Ok(Reply::Return((queue.present() & flags) << 16 | queue.changes.take(flags)))
}

#[cfg(kani)]
mod proofs;
