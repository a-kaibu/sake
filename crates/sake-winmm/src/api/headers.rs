//! WAVEHDR を読み、準備し、装置の列へ足す waveOut の関数。

use sake_winmm_core::wave::header::{self, Turn};
use sake::win::args::{DataLength, WaveOut};
use crate::cases::WinmmCase;
use kome::ProcessId;
use super::super::device::{Buffer, Looping};
use super::super::Winmm;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::{Env, Reply, state};
use super::*;

/// WAVEHDR の (lpData, dwBufferLength, dwFlags, dwLoops)。
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, u32, u32) -> Result<[u32; 4], End>)]
pub(super) fn header(process: ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32, size: u32) -> Result<[u32; 4], End> {
    if size < WAVEHDR_LEN {
        return Err(unsupported(api, WinmmCase::WaveHeaderTooSmall));
    }
    let words = read_words::<6>(process, env, addr)?.ok_or(unsupported(api, WinmmCase::UnreadableWaveHeader))?;
    let [data, len, _, _, flags, loops] = words;
    Ok([data, len, flags, loops])
}

/// dwFlags を `flags` にする。
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, u32, u32) -> Result<(), End>)]
pub(super) fn set_flags(process: ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32, flags: u32) -> Result<(), End> {
    if write_word(process, env, addr.wrapping_add(FLAGS_AT), flags)? { Ok(()) } else { Err(unsupported(api, WinmmCase::UnwritableWaveHeader)) }
}

/// 無い装置なら MMSYSERR_INVALHANDLE。他は header::PREPARED を立てて MMSYSERR_NOERROR。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn wave_out_prepare_header(ctx: &mut Ctx<'_, '_, Winmm>, (handle, addr, size): (WaveOut, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "waveOutPrepareHeader";
    let (winmm, core, env) = ctx.parts();
    if let Err(reply) = wave_of(winmm, handle.0) {
        return Ok(reply);
    }
    let [_, _, flags, _] = header(core.process, env, API, addr.get(), size.0)?;
    set_flags(core.process, env, API, addr.get(), flags | header::PREPARED)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// 無い装置なら MMSYSERR_INVALHANDLE、列にあれば WAVERR_STILLPLAYING。他は header::PREPARED を下ろして MMSYSERR_NOERROR。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn wave_out_unprepare_header(ctx: &mut Ctx<'_, '_, Winmm>, (handle, addr, size): (WaveOut, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "waveOutUnprepareHeader";
    if let Err(reply) = wave_of(ctx.dll(), handle.0) {
        return Ok(reply);
    }
    settle(ctx, handle.0)?;
    let (winmm, core, env) = ctx.parts();
    let [_, _, flags, _] = header(core.process, env, API, addr.get(), size.0)?;
    let queued = winmm.waves.get(&handle.0).is_some_and(|wave| wave.device.queued(addr.get()));
    if queued {
        return Ok(Reply::Return(WAVERR_STILLPLAYING));
    }
    set_flags(core.process, env, API, addr.get(), Turn::Unprepared.flags(flags))?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// 無い装置なら MMSYSERR_INVALHANDLE、準備していなければ WAVERR_UNPREPARED。他は header::IN_QUEUE を立てて装置の列の終わりへ足し、通知のスレッドを起こして MMSYSERR_NOERROR。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn wave_out_write(ctx: &mut Ctx<'_, '_, Winmm>, (handle, addr, size): (WaveOut, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "waveOutWrite";
    let (winmm, core, env) = ctx.parts();
    if let Err(reply) = wave_of(winmm, handle.0) {
        return Ok(reply);
    }
    let [data, len, flags, loops] = header(core.process, env, API, addr.get(), size.0)?;
    if flags & header::PREPARED == 0 {
        return Ok(Reply::Return(WAVERR_UNPREPARED));
    }
    let settled = settle(ctx, handle.0)?;
    let (winmm, core, env) = ctx.parts();
    let wave = winmm.waves.get_mut(&handle.0).ok_or(state("装置が無い"))?;
    if wave.device.queued(addr.get()) {
        return Err(unsupported(API, WinmmCase::ResendQueuedBuffer));
    }
    let block = u32::from(wave.device.pcm().block());
    if !len.is_multiple_of(block) {
        return Err(unsupported(API, WinmmCase::LengthNotFrameMultiple));
    }
    set_flags(core.process, env, API, addr.get(), Turn::Queued.flags(flags))?;
    let looping = Looping { begin: flags & header::BEGIN_LOOP != 0, end: flags & header::END_LOOP != 0, count: loops };
    winmm.waves.get_mut(&handle.0).ok_or(state("装置が無い"))?.device.write(Buffer { header: addr.get(), data, len, looping }, settled);
    wake(ctx, handle.0)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}
