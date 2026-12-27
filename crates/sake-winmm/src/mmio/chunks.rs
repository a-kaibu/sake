//! RIFF の塊と FOURCC の mmio の関数。

use sake::win::args::{Flags, MmioHandle};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake_winmm_core::riff::Find;
use super::super::Winmm;
use super::super::api::write_word;
use super::super::needs::{self};
use super::*;

/// # 契約
/// - 拒む: [`Find::of`] の拒む旗、親と同じ塊、読めないか書けない MMCKINFO、[`begin`] の拒むものは `Unsupported`
/// - 後: dwFlags を 0 にして降り、0 か mmio のエラー。NULL と閉じた番号は dwFlags だけを 0 にして 0x102 @test(sake::guests mmiomem::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_descend(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, parent, flags): (MmioHandle, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioDescend";
    if info == parent {
        return Err(unsupported(API, WinmmCase::ChunkIsItsParent));
    }
    let find = Find::of(flags.0, read_chunk(ctx, API, info.get())?).ok_or(unsupported(API, WinmmCase::OtherMmioFlags))?;
    let parent = if parent.get() == 0 { None } else { Some(read_chunk(ctx, API, parent.get())?) };
    if !write_word(ctx.process(), ctx.env(), info.wrapping_add(FLAGS_AT).get(), 0)? {
        return Err(unsupported(API, WinmmCase::UnwritableChunkInfo));
    }
    begin(ctx, handle.0, DESCEND_INVALID_HANDLE, Operation::Descend { at: info.get(), parent, find })
}

/// # 契約
/// - 拒む: 0 でない旗、読めない MMCKINFO、[`begin`] の拒むものは `Unsupported`
/// - 後: 塊の後へ動くか、作った塊の大きさを書いて 0。NULL と閉じた番号は 0x107 @test(sake::guests mmiomem::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_ascend(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioAscend";
    if flags.0 != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    let chunk = read_chunk(ctx, API, info.get())?;
    begin(ctx, handle.0, CHUNK_INVALID_HANDLE, Operation::Ascend { at: info.get(), chunk })
}

/// # 契約
/// - 拒む: [`begin`] の拒むもの
/// - 後: 塊の頭を書いて 0 か mmio のエラー。NULL と閉じた番号は 0x107 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_create_chunk(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Reply, End> {
    begin(ctx, handle.0, CHUNK_INVALID_HANDLE, Operation::CreateChunk { at: info.get(), flags: flags.0 })
}

/// 名前 `text` の FOURCC を答える (mmioStringToFOURCCA と mmioStringToFOURCCW)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`fourcc`]。大文字にする空でない名前なら [`first_raise`] @test(sake::guests mmiofirst::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &[u8], bool) -> Result<Reply, End>)]
pub(super) fn answer_fourcc(ctx: &mut Ctx<'_, '_, Winmm>, text: &[u8], upper: bool) -> Result<Reply, End> {
    if upper && !text.is_empty() {
        first_raise(ctx)?;
    }
    Ok(Reply::Return(fourcc(text, upper)))
}

/// # 契約
/// - 拒む: 0・MMIO_TOUPPER 以外の旗、NULL か MAX_PATH を超える名前、ASCII でない名前は `Unsupported`
/// - 後: [`answer_fourcc`] の答え。読めない名前は access violation @test(sake::guests mmiofirst::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_string_to_fourcc_a(ctx: &mut Ctx<'_, '_, Winmm>, (text, flags): (Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioStringToFOURCCA";
    if flags.0 & !MMIO_TOUPPER != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    let upper = flags.0 != 0;
    first_use(ctx)?;
    let at = ctx.at();
    let text = match sake_kernel32::folders::read_name(ctx.process(), ctx.env(), at, API, text.get())? {
        Ok(text) => text,
        Err(raised) => return Ok(raised),
    };
    if !text.is_ascii() {
        return Err(unsupported(API, WinmmCase::NonAsciiFourcc));
    }
    answer_fourcc(ctx, &text, upper)
}

/// # 契約
/// - 拒む: 0・MMIO_TOUPPER 以外の旗、NULL か MAX_PATH を超える名前、ANSI にできない名前、大文字にする ASCII でない名前は `Unsupported`
/// - 後: [`answer_fourcc`] の答え (名前は ANSI にしてから見る)。読めない名前は access violation @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_string_to_fourcc_w(ctx: &mut Ctx<'_, '_, Winmm>, (text, flags): (Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioStringToFOURCCW";
    if flags.0 & !MMIO_TOUPPER != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    let upper = flags.0 != 0;
    first_use(ctx)?;
    let text = match needs::read_wide_name(ctx, API, text.get())? {
        Ok(text) => text,
        Err(raised) => return Ok(raised),
    };
    if upper && !text.is_ascii() {
        return Err(unsupported(API, WinmmCase::NonAsciiFourcc));
    }
    answer_fourcc(ctx, &text, upper)
}
