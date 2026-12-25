//! ソース声だけにある IXAudio2SourceVoice の方法。

use super::args::{OperationArg, PlayFlags, SampleRate, StateFlags, VoiceRef};
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::leaf::then;
use sake_xaudio2_core::engine::Change;
use sake_xaudio2_core::queue::{Asked, Buffer, Place, Region};
use sake_xaudio2_core::units::{Context, Frames, Rate, Ratio, SampleData};
use sake_xaudio2_core::voice::{Source, VoiceId};

use super::cases::Xaudio2Case;
use super::engine::NO_SET;
use super::making::{NO_PITCH, NO_SRC};
use super::state::{Xaudio2, caller, time, voice};
use super::voice::{change, put};
use super::{Next, REFUSED, S_OK, service};

/// XAUDIO2_END_OF_STREAM。
const END_OF_STREAM: u32 = 0x40;
/// XAUDIO2_PLAY_TAILS。
const PLAY_TAILS: u32 = 0x20;
/// XAUDIO2_VOICE_NOSAMPLESPLAYED。
const NO_PLAYED: u32 = 0x100;
/// 一つのバッファのバイト数の上限 (XAUDIO2_MAX_BUFFER_BYTES)。
const MOST_BYTES: u32 = 0x8000_0000;

/// ソース声 `this` のエンジンの番地とソース声の状態と、作った旗。
fn source<'c>(ctx: &'c Ctx<'_, '_, Xaudio2>, api: &'static str, this: u32) -> Result<(u32, u32, &'c Source), End> {
    let (engine, found) = voice(ctx, api, this)?;
    let source = found.source().ok_or(unsupported(api, Xaudio2Case::NotVoice))?;
    Ok((engine, found.flags(), source))
}

/// IXAudio2SourceVoice::Start。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, PlayFlags, OperationArg)) -> Result<Reply, End>)]
pub(super) fn start(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), PlayFlags(flags), OperationArg(set)): (VoiceRef, PlayFlags, OperationArg)) -> Result<Reply, End> {
    let (engine, ..) = source(ctx, "IXAudio2SourceVoice::Start", this)?;
    if flags != 0 || set == NO_SET { Ok(Reply::Return(REFUSED)) } else { change(ctx, engine, this, set, Change::Start) }
}

/// IXAudio2SourceVoice::Stop。XAUDIO2_PLAY_TAILS (効果の尾を残す) は受ける。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, PlayFlags, OperationArg)) -> Result<Reply, End>)]
pub(super) fn stop(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), PlayFlags(flags), OperationArg(set)): (VoiceRef, PlayFlags, OperationArg)) -> Result<Reply, End> {
    let (engine, ..) = source(ctx, "IXAudio2SourceVoice::Stop", this)?;
    if flags & !PLAY_TAILS != 0 || set == NO_SET { Ok(Reply::Return(REFUSED)) } else { change(ctx, engine, this, set, Change::Stop) }
}

/// IXAudio2SourceVoice::ExitLoop。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, OperationArg)) -> Result<Reply, End>)]
pub(super) fn exit_loop(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), OperationArg(set)): (VoiceRef, OperationArg)) -> Result<Reply, End> {
    let (engine, ..) = source(ctx, "IXAudio2SourceVoice::ExitLoop", this)?;
    if set == NO_SET { Ok(Reply::Return(REFUSED)) } else { change(ctx, engine, this, set, Change::ExitLoop) }
}

/// IXAudio2SourceVoice::SubmitSourceBuffer — XAUDIO2_BUFFER の九つの語。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va, Va)) -> Result<Reply, End>)]
pub(super) fn submit_source_buffer(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), buffer, table): (VoiceRef, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2SourceVoice::SubmitSourceBuffer";
    let (engine, _, found) = source(ctx, API, this)?;
    let align = found.format().align();
    if buffer.get() == 0 || table.get() != 0 {
        return Ok(Reply::Return(REFUSED));
    }
    let [flags, bytes, data, begin, length, loop_begin, loop_length, loops, context] = match ctx.read_or_raise::<[u32; 9]>(buffer)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if flags & !END_OF_STREAM != 0 || data == 0 || !(1..=MOST_BYTES).contains(&bytes) || bytes.checked_rem(align) != Some(0) {
        return Ok(Reply::Return(REFUSED));
    }
    let frames = bytes.checked_div(align).ok_or(sake::win::state("XAudio2 の標本の大きさが 0"))?;
    let Some(region) = Region::new(Frames(frames), Asked { begin, length, loop_begin, loop_length, loops }) else { return Ok(Reply::Return(REFUSED)) };
    let place = if flags == 0 { Place::Middle } else { Place::Last };
    let made = Buffer::new(SampleData(data), Context(context), place, region);
    let (from, now) = (caller(ctx, engine)?, time(ctx));
    let taken = ctx.dll_mut().instance_mut(engine)?.engine.submit(VoiceId(this), made, from, now);
    service::poke(ctx, engine)?;
    Ok(Reply::Return(if taken.is_ok() { S_OK } else { REFUSED }))
}

/// IXAudio2SourceVoice::FlushSourceBuffers。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef,)) -> Result<Reply, End>)]
pub(super) fn flush_source_buffers(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this),): (VoiceRef,)) -> Result<Reply, End> {
    let (engine, ..) = source(ctx, "IXAudio2SourceVoice::FlushSourceBuffers", this)?;
    change(ctx, engine, this, 0, Change::Flush)
}

/// 止めたエンジンの声の掃き出しの、次の知らせ。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<Reply, End>)]
pub(super) fn flushing(ctx: &mut Ctx<'_, '_, Xaudio2>, this: u32) -> Result<Reply, End> {
    let Some(engine) = ctx.dll().voices.get(&this).copied() else { return Ok(Reply::Return(S_OK)) };
    match ctx.dll_mut().instance_mut(engine)?.engine.flush(VoiceId(this)) {
        Some(tell) => service::call(ctx, tell, then::<Xaudio2>(&Next::Flushing { voice: this })),
        None => Ok(Reply::Return(S_OK)),
    }
}

/// IXAudio2SourceVoice::Discontinuity。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef,)) -> Result<Reply, End>)]
pub(super) fn discontinuity(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this),): (VoiceRef,)) -> Result<Reply, End> {
    let (engine, ..) = source(ctx, "IXAudio2SourceVoice::Discontinuity", this)?;
    change(ctx, engine, this, 0, Change::Discontinuity)
}

/// IXAudio2SourceVoice::GetState — XAUDIO2_VOICE_STATE。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va, StateFlags)) -> Result<Reply, End>)]
pub(super) fn get_state(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), out, StateFlags(flags)): (VoiceRef, Va, StateFlags)) -> Result<Reply, End> {
    let (_, _, found) = source(ctx, "IXAudio2SourceVoice::GetState", this)?;
    let queue = found.queue();
    let (context, queued, played) = (queue.current().0, queue.queued(), queue.played());
    if out.get() == 0 {
        return Ok(Reply::Return(S_OK));
    }
    let mut bytes = le_bytes(&[context, queued]);
    if flags & NO_PLAYED == 0 {
        bytes.extend_from_slice(&played.to_le_bytes());
    }
    put(ctx, out, &bytes)
}

/// IXAudio2SourceVoice::SetFrequencyRatio — 1/1024 から作った時の上限までに収める。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, f32, OperationArg)) -> Result<Reply, End>)]
pub(super) fn set_frequency_ratio(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), ratio, OperationArg(set)): (VoiceRef, f32, OperationArg)) -> Result<Reply, End> {
    let (engine, flags, found) = source(ctx, "IXAudio2SourceVoice::SetFrequencyRatio", this)?;
    let most = found.most();
    if set == NO_SET || flags & (NO_PITCH | NO_SRC) != 0 {
        return Ok(Reply::Return(REFUSED));
    }
    change(ctx, engine, this, set, Change::Ratio(Ratio::clamped(ratio, most)))
}

/// IXAudio2SourceVoice::GetFrequencyRatio — 使っている比。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn get_frequency_ratio(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Reply, End> {
    let (_, flags, found) = source(ctx, "IXAudio2SourceVoice::GetFrequencyRatio", this)?;
    let ratio = found.ratio().value();
    if out.get() == 0 || flags & (NO_PITCH | NO_SRC) != 0 { Ok(Reply::Return(S_OK)) } else { put(ctx, out, &ratio.to_le_bytes()) }
}

/// IXAudio2SourceVoice::SetSourceSampleRate — バッファの待つ声では変えられない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, SampleRate)) -> Result<Reply, End>)]
pub(super) fn set_source_sample_rate(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), SampleRate(rate)): (VoiceRef, SampleRate)) -> Result<Reply, End> {
    let (engine, flags, found) = source(ctx, "IXAudio2SourceVoice::SetSourceSampleRate", this)?;
    let queued = found.queue().queued();
    let Some(rate) = Rate::new(rate).filter(|_| queued == 0 && flags & (NO_PITCH | NO_SRC) == 0) else { return Ok(Reply::Return(REFUSED)) };
    ctx.dll_mut().instance_mut(engine)?.engine.set_source_rate(VoiceId(this), rate);
    Ok(Reply::Return(S_OK))
}
