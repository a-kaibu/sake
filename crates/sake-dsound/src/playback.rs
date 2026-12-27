//! 二次バッファごとに、仮想時計で消費した完全なフレームをホストへ渡す。
//! COM の番地は 16 の倍数なので、奇数の waveOut の流れとは重ならない。

use sake_num::{Absent, OrAbsent as _};
use crate::cases::DsoundCase;
use super::{Buffer, Kind, api};
use sake_dsound_core::gain;
use sake_dsound_core::frame::start;
use sake::end::End;
use kome::ProcessId;

use sake::win::ctx::{Ctx, DllState as _};
use sake::win::leaf::Loans;
use super::Dsound;
use sake::host::{Output, Sound, SoundStream};
use sake::win::{Env, state};

const API: &str = "IDirectSoundBuffer::Play";

/// 再生中の二次バッファの流れを一度だけ開き、再生の起点から出力を始める。
#[flux_rs::spec(fn(&mut Buffer, &mut Env, u32) -> Result<(), End>)]
pub(super) fn open(buffer: &mut Buffer, env: &mut Env<'_>, target: u32) -> Result<(), End> {
    if buffer.primary.is_some() || buffer.output.is_some() || !buffer.is_playing(env.kernel.now()) {
        return Ok(());
    }
    let rate = buffer.frequency();
    let avg = rate.saturating_mul(u32::from(buffer.wave.align));
    let pcm = sake_winmm::device::Pcm::new(sake_winmm::device::WaveFormat { tag: 1, channels: buffer.wave.channels, rate, avg, block: buffer.wave.align, bits: buffer.wave.bits });
    let format = sake_winmm::device::sound(pcm.ok().filter(|_| rate <= 200_000).ok_or(sake::win::api::unsupported(API, DsoundCase::UnplayablePcm))?);
    env.outputs.push(Output::Sound(Sound::Open { stream: SoundStream(target), format }));
    buffer.output = Some(u64::from(start(buffer.pos, buffer.wave.align)));
    Ok(())
}

/// 開いた出力だけを一度閉じる。
#[flux_rs::spec(fn(&mut Buffer, &mut Env, u32))]
pub(super) fn close(buffer: &mut Buffer, env: &mut Env<'_>, target: u32) {
    if buffer.output.take().is_some() {
        env.outputs.push(Output::Sound(Sound::Close { stream: SoundStream(target) }));
    }
}

/// 実行かプロセスが終わるので、開いた出力を全て閉じる。
pub(super) fn release_host(loans: &mut Loans<'_>, process: ProcessId, env: &mut Env<'_>) {
    let Some((dsound, _, _)) = Dsound::lend(loans, process) else { return };
    for (target, object) in &mut dsound.objects {
        if let Kind::Buffer(buffer) = &mut object.kind {
            close(buffer, env, *target);
        }
    }
}

/// 既に渡した区間を除き、折り返した回数も含めて順に出力する。自然終了なら流れを閉じる。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(), End>)]
pub(super) fn advance(ctx: &mut Ctx<'_, '_, Dsound>, target: u32) -> Result<(), End> {
    let now = ctx.now();
    let Kind::Buffer(buffer) = api::dobject(ctx, API, target)? else { return Err(state("音のバッファが無い")) };
    let Some(mut sent) = buffer.output else { return Ok(()) };
    let play = buffer.playing.ok_or(state("音の再生の起点が無い"))?;
    let (base, len) = buffer.memory.ok_or(state("音のメモリが無い"))?;
    let total = u64::from(play.base).saturating_add(buffer.advanced(play, now));
    let (bits, channels, volume, pan, align) = (buffer.wave.bits, buffer.wave.channels, buffer.volume, buffer.pan, buffer.wave.align);
    let size = u64::from(len);
    let ended = !play.looping && total >= size;
    let until = if ended { size } else { total.saturating_sub(total.checked_rem(u64::from(align)).absent(Absent::DividedByZero, 0)) };
    while sent < until {
        let offset = sent.checked_rem(size).ok_or(state("空の音のバッファ"))?;
        let count = until.saturating_sub(sent).min(size.saturating_sub(offset));
        let addr = base.checked_add(u32::try_from(offset).map_err(|_| state("音の位置"))?).ok_or(state("音の番地"))?;
        let mut bytes = api::dread(ctx, API, addr, u32::try_from(count).map_err(|_| state("音の長さ"))?)?;
        gain::apply(&mut bytes, bits, channels, volume, pan);
        ctx.env().outputs.push(Output::Sound(Sound::Play { stream: SoundStream(target), at: now, bytes }));
        sent = sent.saturating_add(count);
    }
    let (dsound, _, env) = ctx.parts();
    let Some(Kind::Buffer(buffer)) = dsound.objects.get_mut(&target).map(|object| &mut object.kind) else { return Err(state("音のバッファが無い")) };
    if ended {
        close(buffer, env, target);
    } else {
        buffer.output = Some(sent);
    }
    Ok(())
}

/// 移動で飛ばした区間を鳴らさず、次の出力を移動先から始める。
pub(super) fn seek(buffer: &mut Buffer) {
    if buffer.output.is_some() {
        buffer.output = Some(u64::from(start(buffer.pos, buffer.wave.align)));
    }
}
