//! 非同期 (FILE_FLAG_OVERLAPPED) の端の要求と、端そのものの合図。
//!
//! 非同期の端の OVERLAPPED の要求は呼んだスレッドを待たせない。済まなければ ERROR_IO_PENDING を返し、済んだ呼び出しの
//! 答え ([`Done`]) は、後で頼んだプロセスのバッファと OVERLAPPED へ書いて、イベントを (無ければ端を) シグナルにする。
//! 端の合図は、同期の端にもある (Windows 実機 guest/npasync.golden)。

use sake::win::kernel32::pipe::EndKey;
use sake::win::kernel32::pipe::later::Signal as _;
use sake::end::End;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use crate::overlapped::{Unbound, quieter};
use sake::win::kernel32::ports::Binding;
use sake::win::{Reply, state};

/// 端 `end` の長さを聞いた: 合図はシグナルになる。
///
/// # 契約
/// - 拒む: 合図を送れなければ `End`
/// - 後: 名前のパイプの端の合図はシグナル @test(sake::guests npasync::the_default_host_matches_windows)
pub(crate) fn sized(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey) -> Result<(), End> {
    match ctx.dll().pipes.lamp(end) {
        Some(lamp) => lamp.set(ctx.env(), 1),
        None => Ok(()),
    }
}

/// 端 `end` を完了ポートに結べるか。
///
/// # 契約
/// - 拒む: 他のプロセスの作った端は `Unsupported`
/// - 後: 非同期でまだ結んでいない端なら結べる @test(sake::guests npport::the_default_host_matches_windows)
pub(crate) fn bindable(ctx: &Ctx<'_, '_, Kernel32>, end: EndKey) -> Result<Result<(), Unbound>, End> {
    let open = ctx.dll().pipes.ends.get(&end).ok_or(state("結ぶハンドルの指すパイプの端が無い"))?;
    let Some(lamp) = open.lamp.filter(|lamp| lamp.overlapped) else { return Ok(Err(Unbound::Synchronous)) };
    if lamp.process != ctx.process() {
        return Err(unsupported("CreateIoCompletionPort", Kernel32Case::OtherProcessPort));
    }
    Ok(if open.bound.is_some() { Err(Unbound::Bound) } else { Ok(()) })
}

/// [`bindable`] な端 `end` を `binding` のポートに結ぶ。
///
/// # 契約
/// - 後: 端は `binding` に結ばれる @test(sake::guests npport::the_default_host_matches_windows)
pub(crate) fn bind(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey, binding: Binding) {
    if let Some(open) = ctx.dll_mut().pipes.ends.get_mut(&end) {
        open.bound = Some(binding);
    }
}

/// パイプの端の SetFileCompletionNotificationModes。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 知らない旗か、非同期でない端に 0 でない旗は ERROR_INVALID_PARAMETER で FALSE。他は知らせを消して TRUE @test(sake::guests npport::the_default_host_matches_windows)
pub(crate) fn quieten(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey, flags: u32) -> Result<Reply, End> {
    let open = ctx.dll().pipes.ends.get(&end).ok_or(state("旗を変える端が無い"))?;
    let known = open.lamp.filter(|lamp| lamp.overlapped).map(|_| open.quiet);
    let Some(quiet) = quieter(known, flags) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if let Some(open) = ctx.dll_mut().pipes.ends.get_mut(&end) {
        open.quiet = quiet;
    }
    Ok(Reply::Return(TRUE))
}
