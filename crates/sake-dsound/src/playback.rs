//! 二次バッファごとに、仮想時計で消費した完全なフレームをホストへ渡す。
//! COM の番地は 16 の倍数なので、奇数の waveOut の流れとは重ならない。

use sake_dsound_core::clock;
use crate::cases::DsoundCase;
use super::{Buffer, Kind, api};
use sake_dsound_core::gain;
use sake_dsound_core::frame::start;
use sake::end::End;
use kome::ProcessId;

use sake::win::api::Dll;
use sake::win::ctx::Ctx;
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
    let avg = clock::average(rate, buffer.wave.align);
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
    let Some(dsound) = loans.kept::<Dsound>(process, Dll::Dsound) else { return };
    for (target, object) in &mut dsound.objects {
        if let Kind::Buffer(buffer) = &mut object.kind {
            close(buffer, env, *target);
        }
    }
}

/// バッファ `target` の状態と、ホストへ出力を知らせる入口を同時に借りる。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(&mut Buffer, &mut Env), End>)]
pub(super) fn lent<'a, 'e>(ctx: &'a mut Ctx<'_, 'e, Dsound>, target: u32) -> Result<(&'a mut Buffer, &'a mut Env<'e>), End> {
    let (dsound, _, env) = ctx.parts();
    let Some(Kind::Buffer(buffer)) = dsound.objects.get_mut(&target).map(|object| &mut object.kind) else { return Err(state("音のバッファが無い")) };
    Ok((buffer.as_mut(), env))
}

/// 既に渡した区間を除き、折り返した回数も含めて順に出力する。自然終了なら流れを閉じる。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(), End>)]
pub(super) fn advance(ctx: &mut Ctx<'_, '_, Dsound>, target: u32) -> Result<(), End> {
    let now = ctx.now();
    let Kind::Buffer(buffer) = api::dobject(ctx, API, target)? else { return Err(state("音のバッファが無い")) };
    let Some(sent) = buffer.output else { return Ok(()) };
    let play = buffer.playing.ok_or(state("音の再生の起点が無い"))?;
    let (base, len) = buffer.memory.ok_or(state("音のメモリが無い"))?;
    let total = clock::Total::from_base(play.base, buffer.advanced(play, now));
    let (shape, level) = (gain::Shape { bits: buffer.wave.bits, channels: buffer.wave.channels }, gain::Level { volume: buffer.volume, pan: buffer.pan });
    let align = buffer.wave.align;
    let ring = clock::Ring(len);
    let (until, ended) = ring.until(total, align, play.looping);
    let mut sent = clock::Total(sent);
    while sent < until {
        let (offset, count) = ring.chunk(sent, until).ok_or(state("空の音のバッファ"))?;
        let mut bytes = api::dread(ctx, API, clock::Memory(base).address(offset), count)?;
        gain::apply(&mut bytes, shape, level);
        ctx.env().outputs.push(Output::Sound(Sound::Play { stream: SoundStream(target), at: now, bytes }));
        sent = sent.passed(count);
    }
    let (buffer, env) = lent(ctx, target)?;
    if ended {
        close(buffer, env, target);
    } else {
        buffer.output = Some(sent.0);
    }
    Ok(())
}
