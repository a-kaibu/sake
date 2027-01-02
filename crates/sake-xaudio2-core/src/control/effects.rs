//! 声の効果 (XAPO) を変える方法と、効果に設定を尋ねる方法。

use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::playing::change;
use super::{Call, Controlling, NO_SET, Outcome, REFUSED, Request, S_OK, found, method};
use crate::args::{ByteCount, EffectIndex, OperationArg, VoiceRef};
use crate::engine::Change;

/// IXAudio2Voice::EnableEffect と DisableEffect — 番号の効果が無ければ断る。`ON` が真なら掛ける。
pub struct Switch<const ON: bool>;

/// IXAudio2Voice::EnableEffect。
pub type EnableEffect = Switch<true>;
/// IXAudio2Voice::DisableEffect。
pub type DisableEffect = Switch<false>;

impl<const ON: bool> Request for Switch<ON> {
    type Args = (VoiceRef, EffectIndex, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), EffectIndex(index), OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, voice) = found(state.engines, state.voices, this)?;
        if set == NO_SET || voice.rack().effect(index).is_none() {
            return Ok(Outcome::Answer(REFUSED));
        }
        change(state, engine, this, set, Change::EffectSwitch { at: index, on: ON })
    }
}

/// IXAudio2Voice::SetEffectParameters — 番号の効果が無ければ断る。IXAPOParameters の無い効果には何もしない。
pub struct SetParameters;

impl Request for SetParameters {
    type Args = (VoiceRef, EffectIndex, Va, ByteCount, OperationArg);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), EffectIndex(index), parameters, ByteCount(bytes), OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let (engine, voice) = found(state.engines, state.voices, this)?;
        let Some(effect) = voice.rack().effect(index).filter(|_| set != NO_SET && parameters.get() != 0 && bytes != 0) else { return Ok(Outcome::Answer(REFUSED)) };
        if effect.parameters.is_none() {
            return Ok(Outcome::Answer(S_OK));
        }
        let data = state.guest.read_vec(parameters, sake_num::host_len(bytes))?;
        change(state, engine, this, set, Change::EffectParameters { at: index, bytes: data })
    }
}

/// IXAudio2Voice::GetEffectParameters — 番号の効果が無ければ断る。
pub struct GetParameters;

impl Request for GetParameters {
    type Args = (VoiceRef, EffectIndex, Va, ByteCount);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), EffectIndex(index), out, ByteCount(bytes)): Self::Args) -> Result<Outcome, Halt> {
        let (_, voice) = found(state.engines, state.voices, this)?;
        let Some(effect) = voice.rack().effect(index).filter(|_| out.get() != 0 && bytes != 0) else { return Ok(Outcome::Answer(REFUSED)) };
        match effect.parameters {
            Some(on) => {
                let object = on.0.get();
                let target = method(&mut state.guest, object, 4)?;
                Ok(Outcome::Call(Call { target, args: vec![object, out.get(), bytes] }))
            }
            None => Ok(Outcome::Answer(S_OK)),
        }
    }
}
