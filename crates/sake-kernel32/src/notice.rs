//! 記憶域の要求にならない OVERLAPPED (パイプと NUL の読み書き、LockFileEx・UnlockFileEx) の、結果の置き場と済んだ知らせのイベント。
//!
//! 呼ぶと Internal が STATUS_PENDING になり、要求が装置に届いて済めば (失敗でも)、Internal に NTSTATUS、InternalHigh に
//! 転送量が入り、イベントがシグナルになる。その前に断られた要求は STATUS_PENDING を残す
//! (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。ファイルの読み書きは [`super::overlapped`] が扱う。
//! 規則は [`sake_kernel32_core::notice`] にあり、ここは呼び出しの文脈とつなぐだけ。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::kernel32::notice::Notice;
use sake::win::kernel32::overlapped::Status;
use sake::win::kernel32::Kernel32;
use sake::win::step::{self, Answer, Halt};
use sake_kernel32_core::notice::{self, Area};
use sake::win::error::WinError;

/// [`Sheet`] の操作の失敗を、返事かこの実行の終わりにする。
fn replied<T>(ctx: &Ctx<'_, '_, Kernel32>, outcome: Result<T, Halt>) -> Result<Result<T, Reply>, End> {
    match outcome {
        Ok(value) => Ok(Ok(value)),
        Err(halt) => step::halted("GetOverlappedResult", ctx.at(), halt).map(Err),
    }
}

/// [`Sheet`] の操作の、値を返さない失敗。
fn ran(ctx: &Ctx<'_, '_, Kernel32>, outcome: Result<(), Halt>) -> Result<(), End> {
    replied(ctx, outcome)?.map_err(|_| sake::win::state("メモリに触れない操作が例外になった"))
}

/// [`notice::area`]。
pub(super) fn area(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32) -> Result<Result<Area, Reply>, End> {
    let outcome = notice::area(ctx, at);
    replied(ctx, outcome)
}

/// [`notice::begun`]。
pub(super) fn begun(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32) -> Result<Result<Area, Reply>, End> {
    let outcome = notice::begun(ctx, at);
    replied(ctx, outcome)
}

/// [`notice::placed`]。
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Kernel32>, area: Option<Area>, reading: bool) -> Result<Result<Option<Notice>, WinError>, End> {
    let outcome = notice::placed(ctx, area, reading);
    replied(ctx, outcome)?.map_err(|_| sake::win::state("要求を始める操作が例外になった"))
}

/// [`notice::kept`]。
pub(super) fn kept(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Notice) -> Result<(), End> {
    let outcome = notice::kept(ctx, notice);
    ran(ctx, outcome)
}

/// [`notice::left`]。
pub(super) fn left(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Notice) -> Result<(), End> {
    let outcome = notice::left(ctx, notice);
    ran(ctx, outcome)
}

/// [`notice::finished`]。
///
/// # Errors
///
/// 合図を送れなければ `End`。
pub fn finished(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Option<Notice>, status: Status, count: u32) -> Result<Reply, End> {
    let outcome: Result<Answer, Halt> = notice::finished(ctx, notice, status, count);
    step::concluded(ctx, "GetOverlappedResult", outcome)
}
