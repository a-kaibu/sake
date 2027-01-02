//! ソース声の再生を変える方法。

use sake_winapi::guest::Va;
use sake_winapi::step::Halt;
use sake_vector::real::Real;

use super::{Controlling, NO_SET, Outcome, REFUSED, Request, S_OK, caller, found, instance_mut, operation_set};
use crate::args::{OperationArg, PlayFlags, SampleRate, VoiceRef};
use crate::engine::{Change, Time};
use crate::queries::VoiceCase;
use crate::queue::{Asked, Buffer, Place};
use crate::units::{Context, Rate, Ratio, SampleData};
use crate::voice::{NO_PITCH, NO_SRC, Source, VoiceId};

/// XAUDIO2_END_OF_STREAM。
const END_OF_STREAM: u32 = 0x40;
/// XAUDIO2_PLAY_TAILS。
const PLAY_TAILS: u32 = 0x20;
/// 一つのバッファのバイト数の上限 (XAUDIO2_MAX_BUFFER_BYTES)。
const MOST_BYTES: u32 = 0x8000_0000;

/// ソース声 `this` のエンジンの番地と旗とソース声の状態。
fn source<'a>(state: &'a Controlling<'_>, this: u32) -> Result<(u32, u32, &'a Source), Halt> {
    let (engine, voice) = found(state.engines, state.voices, this)?;
    let source = voice.source().ok_or(Halt::Refused(VoiceCase::NotVoice.into()))?;
    Ok((engine, voice.flags(), source))
}

/// 変更を頼む (組があれば CommitChanges まで溜める)。
pub(crate) fn change(state: &mut Controlling<'_>, engine: u32, this: u32, set: u32, change: Change) -> Result<Outcome, Halt> {
    let (from, now) = (caller(state, engine)?, state.now);
    let tell = instance_mut(state, engine)?.engine.change(VoiceId(this), operation_set(set), change, from, now);
    Ok(Outcome::Changed { engine, voice: this, tell, answer: S_OK })
}

/// IXAudio2SourceVoice::Start。
pub struct Start;

impl Request for Start {
    type Args = (VoiceRef, PlayFlags, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), PlayFlags(flags), OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, ..) = source(state, this)?;
        if flags != 0 || set == NO_SET { Ok(Outcome::Answer(REFUSED)) } else { change(state, engine, this, set, Change::Start) }
    }
}

/// IXAudio2SourceVoice::Stop。XAUDIO2_PLAY_TAILS (効果の尾を残す) は受ける。
pub struct Stop;

impl Request for Stop {
    type Args = (VoiceRef, PlayFlags, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), PlayFlags(flags), OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, ..) = source(state, this)?;
        if flags & !PLAY_TAILS != 0 || set == NO_SET { Ok(Outcome::Answer(REFUSED)) } else { change(state, engine, this, set, Change::Stop) }
    }
}

/// IXAudio2SourceVoice::ExitLoop。
pub struct ExitLoop;

impl Request for ExitLoop {
    type Args = (VoiceRef, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, ..) = source(state, this)?;
        if set == NO_SET { Ok(Outcome::Answer(REFUSED)) } else { change(state, engine, this, set, Change::ExitLoop) }
    }
}

/// IXAudio2SourceVoice::Discontinuity と FlushSourceBuffers。`F` が真なら掃き出し。
pub struct Cut<const F: bool>;

/// IXAudio2SourceVoice::FlushSourceBuffers。
pub type FlushSourceBuffers = Cut<true>;
/// IXAudio2SourceVoice::Discontinuity。
pub type Discontinuity = Cut<false>;

impl<const F: bool> Request for Cut<F> {
    type Args = (VoiceRef,);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this),): Self::Args) -> Result<Outcome, Halt> {
        let (engine, ..) = source(state, this)?;
        change(state, engine, this, 0, if F { Change::Flush } else { Change::Discontinuity })
    }
}

/// IXAudio2SourceVoice::SetFrequencyRatio — 1/1024 から作った時の上限までに収める。
pub struct SetRatio;

impl Request for SetRatio {
    type Args = (VoiceRef, Real, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), ratio, OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, flags, found) = source(state, this)?;
        let most = found.most();
        if set == NO_SET || flags & (NO_PITCH | NO_SRC) != 0 {
            return Ok(Outcome::Answer(REFUSED));
        }
        change(state, engine, this, set, Change::Ratio(Ratio::clamped(f32::from_bits(ratio.bits()), most)))
    }
}

/// IXAudio2SourceVoice::SetSourceSampleRate — バッファの待つ声では変えられない。
pub struct SetRate;

impl Request for SetRate {
    type Args = (VoiceRef, SampleRate);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), SampleRate(rate)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, flags, found) = source(state, this)?;
        let queued = found.queue().queued();
        let Some(rate) = Rate::new(rate).filter(|_| queued == 0 && flags & (NO_PITCH | NO_SRC) == 0) else { return Ok(Outcome::Answer(REFUSED)) };
        instance_mut(state, engine)?.engine.set_source_rate(VoiceId(this), rate);
        Ok(Outcome::Answer(S_OK))
    }
}

/// IXAudio2SourceVoice::SubmitSourceBuffer — XAUDIO2_BUFFER の九つの語。
pub struct Submit;

impl Request for Submit {
    type Args = (VoiceRef, Va, Va);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), buffer, table): Self::Args) -> Result<Outcome, Halt> {
        let (engine, _, found) = source(state, this)?;
        let format = found.format();
        if buffer.get() == 0 || table.get() != 0 {
            return Ok(Outcome::Answer(REFUSED));
        }
        let [flags, bytes, data, begin, length, loop_begin, loop_length, loops, context] = state.guest.words::<9>(buffer)?;
        if flags & !END_OF_STREAM != 0 || data == 0 || !(1..=MOST_BYTES).contains(&bytes) {
            return Ok(Outcome::Answer(REFUSED));
        }
        let Some(region) = format.region(bytes, Asked { begin, length, loop_begin, loop_length, loops }) else { return Ok(Outcome::Answer(REFUSED)) };
        let place = if flags == 0 { Place::Middle } else { Place::Last };
        let made = Buffer::new(SampleData(data), Context(context), place, region);
        let (from, now): (_, Time) = (caller(state, engine)?, state.now);
        let taken = instance_mut(state, engine)?.engine.submit(VoiceId(this), made, from, now);
        Ok(Outcome::Changed { engine, voice: this, tell: None, answer: if taken.is_ok() { S_OK } else { REFUSED } })
    }
}
