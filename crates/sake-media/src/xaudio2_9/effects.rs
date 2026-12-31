//! 声の効果 (XAPO) の方法。

use sake_xaudio2_core::args::{ByteCount, EffectIndex, OperationArg, VoiceRef};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf::call_method;
use sake_xaudio2_core::effects::Leaving;
use sake_xaudio2_core::engine::{Caller, Change};

use super::cases::Xaudio2Case;
use super::chain::{self, After};
use super::engine::NO_SET;
use super::state::{Generation, Xaudio2, caller, voice};
use super::voice::{change, put};
use super::{Next, REFUSED, S_OK};

/// IXAudio2Voice::SetEffectChain — NULL は効果を外して S_OK。数が 0 の列と知らせの中は断る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn set_effect_chain(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), list): (VoiceRef, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2Voice::SetEffectChain";
    let (engine, found) = voice(ctx, API, this)?;
    let channels = found.channels().count();
    if caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(REFUSED));
    }
    let old = chain::opened(ctx, engine, this)?;
    if list.get() == 0 {
        if old.is_empty() {
            return Ok(Reply::Return(S_OK));
        }
        return chain::start(ctx, (engine, this), (Leaving::Replaced, old), None, After::Set);
    }
    supported(ctx, API, engine)?;
    match chain::listed(ctx, API, list, channels)? {
        Ok(None) => Ok(Reply::Return(REFUSED)),
        Ok(Some(listed)) => chain::start(ctx, (engine, this), (Leaving::Replaced, old), Some(listed), After::Set),
        Err(reply) => Ok(reply),
    }
}

/// 効果を扱わないエンジン (2.7) なら止める。
pub(super) fn supported(ctx: &Ctx<'_, '_, Xaudio2>, api: &'static str, engine: u32) -> Result<(), End> {
    if ctx.dll().instance(engine)?.generation == Generation::Current { Ok(()) } else { Err(unsupported(api, Xaudio2Case::LegacyEffect)) }
}

/// IXAudio2Voice::EnableEffect — 番号の効果が無ければ断る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, EffectIndex, OperationArg)) -> Result<Reply, End>)]
pub(super) fn enable_effect(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), EffectIndex(index), OperationArg(set)): (VoiceRef, EffectIndex, OperationArg)) -> Result<Reply, End> {
    switch(ctx, this, index, set, true)
}

/// IXAudio2Voice::DisableEffect — 番号の効果が無ければ断る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, EffectIndex, OperationArg)) -> Result<Reply, End>)]
pub(super) fn disable_effect(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), EffectIndex(index), OperationArg(set)): (VoiceRef, EffectIndex, OperationArg)) -> Result<Reply, End> {
    switch(ctx, this, index, set, false)
}

/// 効果を掛けるかを替える。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, u32, u32, bool) -> Result<Reply, End>)]
fn switch(ctx: &mut Ctx<'_, '_, Xaudio2>, this: u32, index: u32, set: u32, on: bool) -> Result<Reply, End> {
    let (engine, found) = voice(ctx, "IXAudio2Voice::EnableEffect", this)?;
    if set == NO_SET || found.rack().effect(index).is_none() {
        return Ok(Reply::Return(REFUSED));
    }
    change(ctx, engine, this, set, Change::EffectSwitch { at: index, on })
}

/// IXAudio2Voice::GetEffectState — 番号の効果が無ければ、出力先を残す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, EffectIndex, Va)) -> Result<Reply, End>)]
pub(super) fn get_effect_state(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), EffectIndex(index), out): (VoiceRef, EffectIndex, Va)) -> Result<Reply, End> {
    let (_, found) = voice(ctx, "IXAudio2Voice::GetEffectState", this)?;
    match found.rack().enabled(index) {
        Some(on) if out.get() != 0 => put(ctx, out, &u32::from(on).to_le_bytes()),
        Some(_) | None => Ok(Reply::Return(S_OK)),
    }
}

/// IXAudio2Voice::SetEffectParameters — 番号の効果が無ければ断る。IXAPOParameters の無い効果には何もしない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, EffectIndex, Va, ByteCount, OperationArg)) -> Result<Reply, End>)]
pub(super) fn set_effect_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), EffectIndex(index), parameters, ByteCount(bytes), OperationArg(set)): (VoiceRef, EffectIndex, Va, ByteCount, OperationArg)) -> Result<Reply, End> {
    let (engine, found) = voice(ctx, "IXAudio2Voice::SetEffectParameters", this)?;
    let Some(effect) = found.rack().effect(index).filter(|_| set != NO_SET && parameters.get() != 0 && bytes != 0) else { return Ok(Reply::Return(REFUSED)) };
    if effect.parameters.is_none() {
        return Ok(Reply::Return(S_OK));
    }
    let process = ctx.process();
    let read = sake::win::abi::read_vec(process, ctx.env(), parameters, host_len(bytes));
    let at = ctx.at();
    match sake::win::abi::Guest::or_raise(read, at)? {
        Ok(data) => change(ctx, engine, this, set, Change::EffectParameters { at: index, bytes: data }),
        Err(reply) => Ok(reply),
    }
}

/// IXAudio2Voice::GetEffectParameters — 番号の効果が無ければ断る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, EffectIndex, Va, ByteCount)) -> Result<Reply, End>)]
pub(super) fn get_effect_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), EffectIndex(index), out, ByteCount(bytes)): (VoiceRef, EffectIndex, Va, ByteCount)) -> Result<Reply, End> {
    let (_, found) = voice(ctx, "IXAudio2Voice::GetEffectParameters", this)?;
    let Some(effect) = found.rack().effect(index).filter(|_| out.get() != 0 && bytes != 0) else { return Ok(Reply::Return(REFUSED)) };
    match effect.parameters {
        Some(on) => call_method(ctx, ComObject(on.0.get()), 4, vec![Arg::Value(out.get()), Arg::Value(bytes)], &Next::Got),
        None => Ok(Reply::Return(S_OK)),
    }
}
