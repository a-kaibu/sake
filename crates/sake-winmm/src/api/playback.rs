//! 開いた装置を閉じ、止め、再び鳴らし、位置を答える waveOut の関数。

use sake_winmm_core::wave::header::{Position, Reading};
use sake::win::args::{DataLength, WaveOut};
use crate::cases::WinmmCase;
use super::super::device::{Device, Settled};
use super::super::{Notify, Winmm};
use sake::end::End;
use sake::guest::Va;
use sake::host::{Output, Sound, SoundStream};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use super::*;

/// 無い装置なら MMSYSERR_INVALHANDLE、列にバッファが残れば WAVERR_STILLPLAYING。他は閉じた印を付けてホストへ知らせ、通知のスレッドを起こして WOM_CLOSE を届ける。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut,)) -> Result<Reply, End>)]
pub(super) fn wave_out_close(ctx: &mut Ctx<'_, '_, Winmm>, (handle,): (WaveOut,)) -> Result<Reply, End> {
    if let Err(reply) = wave_of(ctx.dll(), handle.0) {
        return Ok(reply);
    }
    settle(ctx, handle.0)?;
    let (winmm, _, env) = ctx.parts();
    let wave = winmm.waves.get_mut(&handle.0).ok_or(state("装置が無い"))?;
    if wave.device.busy() {
        return Ok(Reply::Return(WAVERR_STILLPLAYING));
    }
    wave.closed = true;
    if !winmm.any_open() {
        winmm.loudness.all_closed();
    }
    env.outputs.push(Output::Sound(Sound::Close { stream: SoundStream(handle.0) }));
    wake(ctx, handle.0)?;
    announce(ctx, handle.0, WOM_CLOSE)
}

/// 一時停止・再開・リセットの共通の形。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, fn(&mut Device, Settled) -> Vec<u32>) -> Result<Reply, End>)]
pub(super) fn control(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32, change: fn(&mut Device, Settled) -> Vec<u32>) -> Result<Reply, End> {
    if let Err(reply) = wave_of(ctx.dll(), handle) {
        return Ok(reply);
    }
    let settled = settle(ctx, handle)?;
    let wave = ctx.dll_mut().waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    let done = change(&mut wave.device, settled);
    let notify = wave.notify;
    for header in done {
        let (winmm, core, env) = ctx.parts();
        mark_done(core.process, env, header)?;
        if let Notify::Function { .. } = notify {
            winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?.calls.push_back((WOM_DONE, header));
        } else {
            deliver(ctx, handle, notify, WOM_DONE, header)?;
        }
    }
    wake(ctx, handle)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// 今の位置で一時停止して MMSYSERR_NOERROR。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut,)) -> Result<Reply, End>)]
pub(super) fn wave_out_pause(ctx: &mut Ctx<'_, '_, Winmm>, (handle,): (WaveOut,)) -> Result<Reply, End> {
    control(ctx, handle.0, |device, settled| {
        device.pause(settled);
        Vec::new()
    })
}

/// 一時停止を解いて MMSYSERR_NOERROR。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut,)) -> Result<Reply, End>)]
pub(super) fn wave_out_restart(ctx: &mut Ctx<'_, '_, Winmm>, (handle,): (WaveOut,)) -> Result<Reply, End> {
    control(ctx, handle.0, |device, settled| {
        device.restart(settled.at());
        Vec::new()
    })
}

/// 列の全てのバッファを返して位置を 0 にし、MMSYSERR_NOERROR。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut,)) -> Result<Reply, End>)]
pub(super) fn wave_out_reset(ctx: &mut Ctx<'_, '_, Winmm>, (handle,): (WaveOut,)) -> Result<Reply, End> {
    control(ctx, handle.0, |device, _| device.reset())
}

/// 今の繰り返しを抜けて MMSYSERR_NOERROR (guest/waveloop.golden)。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut,)) -> Result<Reply, End>)]
pub(super) fn wave_out_break_loop(ctx: &mut Ctx<'_, '_, Winmm>, (handle,): (WaveOut,)) -> Result<Reply, End> {
    control(ctx, handle.0, |device, settled| {
        device.break_loop(settled);
        Vec::new()
    })
}

/// 無い装置なら MMSYSERR_INVALHANDLE。他は今の位置をバイト (TIME_MS も Windows と同じくバイト) かサンプルで、下の 32 ビットを書いて MMSYSERR_NOERROR。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn wave_out_get_position(ctx: &mut Ctx<'_, '_, Winmm>, (handle, time, size): (WaveOut, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "waveOutGetPosition";
    let (winmm, core, env) = ctx.parts();
    if let Err(reply) = wave_of(winmm, handle.0) {
        return Ok(reply);
    }
    if size.0 < MMTIME_LEN {
        return Err(unsupported(API, WinmmCase::MmTimeTooSmall));
    }
    let [kind] = read_words::<1>(core.process, env, time.get())?.ok_or(unsupported(API, WinmmCase::UnreadableMmTime))?;
    let now = settle(ctx, handle.0)?.at();
    let (winmm, core, env) = ctx.parts();
    let wave = winmm.waves.get(&handle.0).ok_or(state("装置が無い"))?;
    let bytes = wave.device.position(now);
    let position = Position { bytes, block: u32::from(wave.device.pcm().block()) };
    let Reading { kind, value } = position.read(kind).ok_or(unsupported(API, WinmmCase::OtherTimeUnit))?;
    if !write_word(core.process, env, time.get(), kind)? {
        return Err(unsupported(API, WinmmCase::UnwritableMmTime));
    }
    if !write_word(core.process, env, time.wrapping_add(4).get(), value)? {
        return Err(unsupported(API, WinmmCase::UnwritableMmTime));
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}
