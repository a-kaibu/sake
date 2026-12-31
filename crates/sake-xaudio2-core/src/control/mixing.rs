//! 音量、チャンネルの音量、送りの行列、フィルタを変える方法。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_vector::real::Real;

use super::playing::change;
use super::{Controlling, NO_SET, Outcome, REFUSED, Request, S_OK, caller, found, instance_mut, operation_set};
use crate::args::{ChannelCount, OperationArg, VoiceRef};
use crate::engine::Change;
use crate::levels::{Matrix, bytes_of};
use crate::units::Channels;
use crate::voice::{Filter, Kind, Send, SendFiltering, USE_FILTER, Voice, VoiceId};

/// 音量の大きさの上限 (XAUDIO2_MAX_VOLUME_LEVEL、2^24)。
const LOUDEST: f32 = 16_777_216.0;

/// 番地からの `count` 個の単精度の数。
fn numbers_at(guest: &mut Guest<'_>, at: Va, count: usize) -> Result<Vec<f32>, Halt> {
    let bytes = guest.read_vec(at, bytes_of(count))?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|word| f32::from_le_bytes(*word)).collect())
}

/// 番地の XAUDIO2_FILTER_PARAMETERS。受けないフィルタは `None`。
fn filter_at(guest: &mut Guest<'_>, at: Va) -> Result<Option<Filter>, Halt> {
    let [kind, frequency, damping] = guest.words(at)?;
    Ok(Filter::new(kind, f32::from_bits(frequency), f32::from_bits(damping)))
}

/// 主の声か。
const fn master(voice: &Voice) -> bool {
    matches!(voice.kind(), Kind::Master)
}

/// IXAudio2Voice::SetFilterParameters。
pub struct SetFilter;

impl Request for SetFilter {
    type Args = (VoiceRef, Va, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), parameters, OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, voice) = found(state.engines, state.voices, this)?;
        if set == NO_SET || parameters.get() == 0 || master(voice) || voice.flags() & USE_FILTER == 0 {
            return Ok(Outcome::Answer(REFUSED));
        }
        match filter_at(&mut state.guest, parameters)? {
            Some(filter) => change(state, engine, this, set, Change::Filter(filter)),
            None => Ok(Outcome::Answer(REFUSED)),
        }
    }
}

/// IXAudio2Voice::SetOutputFilterParameters。
pub struct SetOutputFilter;

impl Request for SetOutputFilter {
    type Args = (VoiceRef, VoiceRef, Va, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), VoiceRef(to), parameters, OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, voice) = found(state.engines, state.voices, this)?;
        let target = voice.send_to(to).filter(|send| send.filtering() == SendFiltering::With).map(Send::to);
        let Some(target) = target.filter(|_| set != NO_SET && parameters.get() != 0) else { return Ok(Outcome::Answer(REFUSED)) };
        match filter_at(&mut state.guest, parameters)? {
            Some(filter) => change(state, engine, this, set, Change::SendFilter { to: target, filter }),
            None => Ok(Outcome::Answer(REFUSED)),
        }
    }
}

/// IXAudio2Voice::SetVolume — 負なら逆相。
pub struct SetVolume;

impl Request for SetVolume {
    type Args = (VoiceRef, Real, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), volume, OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let volume = f32::from_bits(volume.bits());
        let (engine, _) = found(state.engines, state.voices, this)?;
        if set == NO_SET || !(-LOUDEST..=LOUDEST).contains(&volume) {
            return Ok(Outcome::Answer(REFUSED));
        }
        let (from, now) = (caller(state, engine)?, state.now);
        instance_mut(state, engine)?.engine.set_volume(VoiceId(this), volume, operation_set(set), from, now);
        Ok(Outcome::Changed { engine, voice: this, tell: None, answer: S_OK })
    }
}

/// IXAudio2Voice::SetChannelVolumes。
pub struct SetChannelVolumes;

impl Request for SetChannelVolumes {
    type Args = (VoiceRef, ChannelCount, Va, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), ChannelCount(channels), levels, OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, voice) = found(state.engines, state.voices, this)?;
        if set == NO_SET || levels.get() == 0 || master(voice) || channels != u32::from(voice.channels().count()) {
            return Ok(Outcome::Answer(REFUSED));
        }
        let count = voice.levels().len();
        let levels = numbers_at(&mut state.guest, levels, count)?;
        let (from, now) = (caller(state, engine)?, state.now);
        instance_mut(state, engine)?.engine.set_levels(VoiceId(this), levels, operation_set(set), from, now);
        Ok(Outcome::Changed { engine, voice: this, tell: None, answer: S_OK })
    }
}

/// IXAudio2Voice::SetOutputMatrix。
pub struct SetOutputMatrix;

impl Request for SetOutputMatrix {
    type Args = (VoiceRef, VoiceRef, ChannelCount, ChannelCount, Va, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), VoiceRef(to), ChannelCount(from), ChannelCount(into), levels, OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, voice) = found(state.engines, state.voices, this)?;
        let Some(send) = voice.send_to(to).filter(|_| set != NO_SET && levels.get() != 0) else { return Ok(Outcome::Answer(REFUSED)) };
        let target = send.to();
        let fits = state.engines.get(&engine).and_then(|held| held.engine.voice(target)).is_some_and(|found| u32::from(voice.channels().count()) == from && u32::from(found.channels().count()) == into);
        if !fits {
            return Ok(Outcome::Answer(REFUSED));
        }
        let shape = Channels::new(from).zip(Channels::new(into)).ok_or(Halt::Broken(sake_core::end::Broken::State("XAudio2 の行列の形が範囲の外")))?;
        let levels = numbers_at(&mut state.guest, levels, Matrix::cells(shape.0, shape.1))?;
        let matrix = Matrix::new(shape.0, shape.1, levels).ok_or(Halt::Broken(sake_core::end::Broken::State("XAudio2 の行列の数が合わない")))?;
        let (from, now) = (caller(state, engine)?, state.now);
        instance_mut(state, engine)?.engine.set_matrix(VoiceId(this), target, matrix, operation_set(set), from, now);
        Ok(Outcome::Changed { engine, voice: this, tell: None, answer: S_OK })
    }
}
