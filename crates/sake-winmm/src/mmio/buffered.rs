//! 開いたファイルを読み書き・移動し、情報と入れ物を扱う mmio の関数。

use sake::win::args::{DataLength, Flags, MmioHandle, Offset, SeekOrigin};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use super::super::Winmm;
use super::*;

/// # 契約
/// - 拒む: 0・MMIO_FHOPEN 以外の旗、[`begin`] の拒むものは `Unsupported`
/// - 後: 書き出して閉じ、0。NULL と閉じた番号は 5。書き出せないか手続きが断れば、その答えでファイルは開いたまま @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_close(ctx: &mut Ctx<'_, '_, Winmm>, (handle, flags): (MmioHandle, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioClose";
    const MMIO_FHOPEN: u32 = 0x10;
    if flags.0 & !MMIO_FHOPEN != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    begin(ctx, handle.0, INVALID_HANDLE, Operation::Close { flags: flags.0 })
}

/// # 契約
/// - 拒む: [`begin`] の拒むもの
/// - 後: 読んだ数。NULL と閉じた番号は -1 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn mmio_read(ctx: &mut Ctx<'_, '_, Winmm>, (handle, to, count): (MmioHandle, Va, DataLength)) -> Result<Reply, End> {
    begin(ctx, handle.0, FAILED, Operation::Read { to: to.get(), count: count.0 })
}

/// # 契約
/// - 拒む: [`begin`] の拒むもの
/// - 後: 書いた数。NULL と閉じた番号は -1 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn mmio_write(ctx: &mut Ctx<'_, '_, Winmm>, (handle, from, count): (MmioHandle, Va, DataLength)) -> Result<Reply, End> {
    begin(ctx, handle.0, FAILED, Operation::Write { from: from.get(), count: count.0 })
}

/// # 契約
/// - 拒む: [`begin`] の拒むもの
/// - 後: 新しい位置。NULL と閉じた番号は -1 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Offset, SeekOrigin)) -> Result<Reply, End>)]
pub(super) fn mmio_seek(ctx: &mut Ctx<'_, '_, Winmm>, (handle, offset, origin): (MmioHandle, Offset, SeekOrigin)) -> Result<Reply, End> {
    begin(ctx, handle.0, FAILED, Operation::Seek { offset: offset.0, origin: origin.0 })
}

/// # 契約
/// - 拒む: 0 でない旗、[`opened`] の拒むもの、書けない MMIOINFO は `Unsupported`
/// - 後: ファイルの状態を MMIOINFO に書いて 0。NULL と閉じた番号は何も書かずに 5 @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_get_info(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioGetInfo";
    if flags.0 != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    first_use(ctx)?;
    let Some(found) = opened(ctx.dll(), API, handle.0)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let words = sake::guest::le_bytes(&found.file.words(handle.0));
    abi::write_bytes(ctx.process(), ctx.env(), info, &words).or_unsupported(API, WinmmCase::UnwritableMmioInfo)?;
    Ok(Reply::Return(DONE))
}

/// # 契約
/// - 拒む: 0 でない旗、[`opened`] の拒むもの、読めない MMIOINFO は `Unsupported`
/// - 後: 呼び手の進めた欄 ([`File::take`]) を取り込んで 0。NULL と閉じた番号は 5 @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_set_info(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioSetInfo";
    if flags.0 != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    first_use(ctx)?;
    let Some(mut found) = opened(ctx.dll(), API, handle.0)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let given = read_info(ctx, API, info.get())?;
    found.file.take(&given);
    ctx.dll_mut().mmio.open.insert(handle.0, found);
    Ok(Reply::Return(DONE))
}

/// # 契約
/// - 拒む: [`begin`] の拒むもの
/// - 後: 入れ物を替えて 0 (旗は見ない)。NULL と閉じた番号は 5 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_set_buffer(ctx: &mut Ctx<'_, '_, Winmm>, (handle, buffer, size, _flags): (MmioHandle, Va, DataLength, Flags)) -> Result<Reply, End> {
    begin(ctx, handle.0, INVALID_HANDLE, Operation::SetBuffer { buffer: buffer.get(), size: size.0 })
}

/// # 契約
/// - 拒む: 0・MMIO_EMPTYBUF 以外の旗、[`begin`] の拒むものは `Unsupported`
/// - 後: 書き出して 0 か 0x106。NULL と閉じた番号は 5 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_flush(ctx: &mut Ctx<'_, '_, Winmm>, (handle, flags): (MmioHandle, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioFlush";
    const MMIO_EMPTYBUF: u32 = 0x10;
    if flags.0 & !MMIO_EMPTYBUF != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    begin(ctx, handle.0, INVALID_HANDLE, Operation::Flush { flags: flags.0 })
}

/// # 契約
/// - 拒む: 読み書きの指定 (下の 2 ビット) 以外の旗、読めない MMIOINFO、[`begin`] の拒むものは `Unsupported`
/// - 後: 入れ物を先へ進めて 0 か mmio のエラー。NULL と閉じた番号は 5 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_advance(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioAdvance";
    /// 読み書きの指定の欄 (MMIO_READ・MMIO_WRITE・MMIO_READWRITE と 3)。
    const MMIO_RWMODE: u32 = 3;
    if flags.0 > MMIO_RWMODE {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    let given = if info.get() == 0 { None } else { Some((info.get(), read_info(ctx, API, info.get())?)) };
    begin(ctx, handle.0, INVALID_HANDLE, Operation::Advance { given, flags: flags.0 })
}
