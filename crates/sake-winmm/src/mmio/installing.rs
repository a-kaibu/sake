//! 手続きへ直に知らせる関数。

use sake::win::args::{MessageNumber, MmioHandle, Param};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use super::super::Winmm;
use super::*;

/// # 契約
/// - 拒む: 開いていない番号 (NULL の答えは測っていない)、[`begin`] の拒むものは `Unsupported`
/// - 後: 手続きの答え @test(sake::guests mmioproc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, MessageNumber, Param, Param)) -> Result<Reply, End>)]
pub(super) fn mmio_send_message(ctx: &mut Ctx<'_, '_, Winmm>, (handle, message, first, second): (MmioHandle, MessageNumber, Param, Param)) -> Result<Reply, End> {
    const API: &str = "mmioSendMessage";
    if opened(ctx.dll(), API, handle.0)?.is_none() {
        return Err(unsupported(API, WinmmCase::UnopenedMmio));
    }
    begin(ctx, handle.0, 0, Operation::Send { message: message.0, first: first.0, second: second.0 })
}
