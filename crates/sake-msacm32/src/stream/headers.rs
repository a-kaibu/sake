//! ACMSTREAMHEADER を読み、準備し、変換する。

use sake_msacm32_core::state::handles::Head;
use sake_msacm32_core::host::{DONE, PREPARED, Status};
use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{AcmHandle, Flags};
use super::super::Msacm32;
use sake_msacm32_core::adpcm::Strides;
use super::super::driver::{INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, put};
use sake_msacm32_core::format::Manner;
use super::super::own::{self, FLAGS, KEPT};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::state;
use super::*;

/// ゲストの ACMSTREAMHEADER の、流れの関数が見る欄。
#[derive(Clone, Copy, Debug)]
pub(super) struct Header {
    /// cbStruct。
    pub(super) size: u32,
    /// fdwStatus。
    pub(super) status: u32,
    /// pbSrc・cbSrcLength・pbDst・cbDstLength。
    pub(super) buffers: Buffers,
}

impl Header {
    /// `addr` から読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `api` の `End`
    /// - 後: 頭の欄 @test(sake::guests acmstream::the_default_host_matches_windows)
    /// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32) -> Result<Header, End>)]
    pub(super) fn read(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, addr: u32) -> Result<Header, End> {
        let [size, status, _, source, given, _, _, target, room]: [u32; 9] =
            abi::read_value(ctx.process(), ctx.env(), Va::new(addr)).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
        Ok(Header { size, status, buffers: Buffers { source, given, target, room } })
    }
}

/// 流れと頭と旗を確かめて頭を読む。
///
/// # 契約
/// - 拒む: 読めない頭なら `End`
/// - 後: [`plain`] の拒む答え、NULL の頭は MMSYSERR_INVALPARAM、他は読んだ頭 @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, (AcmHandle, Va, Flags)) -> Result<Result<Header, u32>, End>)]
pub(super) fn handed(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, (handle, addr, flags): (AcmHandle, Va, Flags)) -> Result<Result<Header, u32>, End> {
    let answer = plain(ctx.dll().handles.streaming(handle.0), flags.0);
    if answer != NOERROR {
        return Ok(Err(answer));
    }
    if addr.get() == 0 {
        return Ok(Err(INVALPARAM));
    }
    Header::read(ctx, api, addr.get()).map(Ok)
}

/// 頭に、用意した流れと元と先を覚える欄 (dwReservedDriver の後ろ) を書く。
///
/// # 契約
/// - 拒む: 書けない頭なら `End`
/// - 後: 流れが決まっていればハンドルと番地と大きさ、無ければ全て 0 @test(sake::guests acmuser::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, Option<(u32, Buffers)>) -> Result<(), End>)]
pub(super) fn keep(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, addr: u32, kept: Option<(u32, Buffers)>) -> Result<(), End> {
    let words = kept.map(|(handle, now)| [handle, now.source, now.given, now.target, now.room]).absent(Absent::Unset, [0; 5]);
    let bytes = sake::guest::le_bytes(&words);
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr.wrapping_add(KEPT)), &bytes).or_unsupported(api, Msacm32Case::UnwritableOut)
}

/// acmStreamPrepareHeader。
///
/// # 契約
/// - 拒む: 読めないか書けない頭なら `End`
/// - 後: 開いていない流れは MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、NULL の頭は MMSYSERR_INVALPARAM、他は小さい cbStruct・NULL の番地・空の元は MMSYSERR_INVALPARAM、用意した頭は MMSYSERR_NOERROR、一つのまとまりに満たない元は ACMERR_NOTPOSSIBLE、足した駆動部の流れは [`own::prepare`] の答え、他は流れと元と先を頭に覚え PREPARED の印を立てて MMSYSERR_NOERROR @test(sake::guests acmuser::the_default_host_matches_windows) @test(sake::guests acmstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_stream_prepare_header(ctx: &mut Ctx<'_, '_, Msacm32>, args: (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "acmStreamPrepareHeader";
    let header = match handed(ctx, API, args)? {
        Ok(header) => header,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    let (handle, addr, _) = args;
    let buffers = header.buffers;
    if header.size < HEADER || buffers.source == 0 || buffers.target == 0 || buffers.given == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if header.status & PREPARED != 0 {
        return Ok(Reply::Return(NOERROR));
    }
    if let Some(reply) = own::prepare(ctx, handle.0, addr.get(), (header.status, buffers))? {
        return Ok(reply);
    }
    let Some(conversion) = ctx.dll().handles.streams.get(&handle.0).map(|stream| stream.conversion) else { return Ok(Reply::Return(INVALHANDLE)) };
    touch(ctx, &conversion)?;
    if conversion.forward(buffers.given).is_none() {
        return Ok(Reply::Return(NOTPOSSIBLE));
    }
    keep(ctx, API, addr.get(), Some((handle.0, buffers)))?;
    put(ctx, API, addr.get(), 4, header.status | PREPARED)?;
    if let Some(stream) = ctx.dll_mut().handles.streams.get_mut(&handle.0) {
        stream.prepared.insert(addr.get(), buffers);
    }
    Ok(Reply::Return(NOERROR))
}

/// acmStreamUnprepareHeader。
///
/// # 契約
/// - 拒む: 読めないか書けない頭なら `End`
/// - 後: 開いていない流れは MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、NULL の頭は MMSYSERR_INVALPARAM、他は用意していない頭は ACMERR_UNPREPARED、他の流れで用意した頭は MMSYSERR_INVALHANDLE、足した駆動部の流れは [`own::unprepare`] の答え。他は覚えた欄を 0 にし、二つの大きさを用意したときのものに戻し、PREPARED の印を下ろし、番地と大きさが用意したときと同じなら MMSYSERR_NOERROR、違えば MMSYSERR_INVALPARAM @test(sake::guests acmuser::the_default_host_matches_windows) @test(sake::guests acmstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_stream_unprepare_header(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, addr, flags): (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "acmStreamUnprepareHeader";
    let header = match handed(ctx, API, (handle, addr, flags))? {
        Ok(header) => header,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    if header.status & PREPARED == 0 {
        return Ok(Reply::Return(UNPREPARED));
    }
    let Some(before) = ctx.dll().handles.prepared(Head { handle: handle.0, at: addr.get() }) else { return Ok(Reply::Return(INVALHANDLE)) };
    if let Some(reply) = own::unprepare(ctx, handle.0, addr.get(), (header.status, header.buffers), before)? {
        return Ok(reply);
    }
    let conversion = ctx.dll_mut().handles.streams.get_mut(&handle.0).map(|stream| {
        stream.prepared.remove(&addr.get());
        stream.conversion
    });
    let Some(conversion) = conversion else { return Ok(Reply::Return(INVALHANDLE)) };
    touch(ctx, &conversion)?;
    put(ctx, API, addr.get(), FLAGS, 0)?;
    keep(ctx, API, addr.get(), None)?;
    put(ctx, API, addr.get(), own::GIVEN, before.given)?;
    put(ctx, API, addr.get(), own::ROOM, before.room)?;
    put(ctx, API, addr.get(), 4, Status(header.status).unprepared())?;
    Ok(Reply::Return(if before == header.buffers { NOERROR } else { INVALPARAM }))
}

/// acmStreamConvert。
///
/// # 契約
/// - 拒む: 読めないか書けない頭と元と先、32 ビットを越える出力なら `End`
/// - 後: 開いていない流れは MMSYSERR_INVALHANDLE、NULL の頭は MMSYSERR_INVALPARAM、用意していない頭は ACMERR_UNPREPARED。他は使った数と書いた数を 0 にし、他の流れで用意した頭は MMSYSERR_INVALHANDLE、知らない旗は MMSYSERR_INVALFLAG、用意したときに収まらない番地と大きさは MMSYSERR_INVALPARAM、他は変換して DONE の印を立て MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_stream_convert(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, addr, flags): (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "acmStreamConvert";
    if !ctx.dll().handles.streaming(handle.0) {
        return Ok(Reply::Return(INVALHANDLE));
    }
    if addr.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let header = Header::read(ctx, API, addr.get())?;
    if header.status & PREPARED == 0 {
        return Ok(Reply::Return(UNPREPARED));
    }
    put(ctx, API, addr.get(), 20, 0)?;
    put(ctx, API, addr.get(), 36, 0)?;
    let Some(before) = ctx.dll().handles.prepared(Head { handle: handle.0, at: addr.get() }) else { return Ok(Reply::Return(INVALHANDLE)) };
    if flags.0 & !CONVERT_FLAGS != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    let now = header.buffers;
    if !before.hold(&now) {
        return Ok(Reply::Return(INVALPARAM));
    }
    if let Some(reply) = own::convert(ctx, handle.0, addr.get(), (header.status, now), flags.0)? {
        return Ok(reply);
    }
    let Some(open) = ctx.dll().handles.streams.get(&handle.0) else { return Ok(Reply::Return(INVALHANDLE)) };
    let (conversion, care, kept) = (open.conversion, open.care, open.strides);
    put(ctx, API, addr.get(), FLAGS, flags.0)?;
    let source = abi::read_vec(ctx.process(), ctx.env(), Va::new(now.source), host_len(now.given)).or_unsupported(API, Msacm32Case::UnreadableArgs)?;
    touch(ctx, &conversion)?;
    let mut strides = if flags.0 & CONVERT_START == 0 { kept } else { Strides::default() };
    let converted = conversion.convert(&source, now.room, Manner { whole: flags.0 & CONVERT_BLOCKALIGN != 0, care }, &mut strides).ok_or(state("変換の大きさ"))?;
    if let Some(open) = ctx.dll_mut().handles.streams.get_mut(&handle.0) {
        open.strides = strides;
    }
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(now.target), &converted.bytes).or_unsupported(API, Msacm32Case::UnwritableOut)?;
    put(ctx, API, addr.get(), 4, header.status | DONE)?;
    put(ctx, API, addr.get(), 20, converted.used)?;
    put(ctx, API, addr.get(), 36, converted.wrote)?;
    Ok(Reply::Return(NOERROR))
}
