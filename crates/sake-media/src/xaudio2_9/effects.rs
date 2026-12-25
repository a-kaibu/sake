//! 声の効果 (XAPO) の方法。効果の列を付けた声は作れないので、どの番号の効果も無い。

use super::args::{ByteCount, EffectIndex, OperationArg, VoiceRef};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_xaudio2_core::engine::Caller;

use super::cases::Xaudio2Case;
use super::state::{Xaudio2, caller, voice};
use super::{REFUSED, S_OK};

/// IXAudio2Voice::SetEffectChain — NULL は効果を外して S_OK。数が 0 の列と知らせの中は断る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn set_effect_chain(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), chain): (VoiceRef, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2Voice::SetEffectChain";
    let (engine, _) = voice(ctx, API, this)?;
    if caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(REFUSED));
    }
    if chain.get() == 0 {
        return Ok(Reply::Return(S_OK));
    }
    match ctx.read_or_raise::<u32>(chain)? {
        Ok(0) => Ok(Reply::Return(REFUSED)),
        Ok(_) => Err(unsupported(API, Xaudio2Case::EffectChain)),
        Err(reply) => Ok(reply),
    }
}

/// IXAudio2Voice::EnableEffect と IXAudio2Voice::DisableEffect。番号の効果が無いので断る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, EffectIndex, OperationArg)) -> Result<Reply, End>)]
pub(super) fn switch_effect(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), EffectIndex(_index), OperationArg(_set)): (VoiceRef, EffectIndex, OperationArg)) -> Result<Reply, End> {
    voice(ctx, "IXAudio2Voice::EnableEffect", this)?;
    Ok(Reply::Return(REFUSED))
}

/// IXAudio2Voice::GetEffectState — 番号の効果が無いので、出力先を残す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, EffectIndex, Va)) -> Result<Reply, End>)]
pub(super) fn get_effect_state(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), EffectIndex(_index), _out): (VoiceRef, EffectIndex, Va)) -> Result<Reply, End> {
    voice(ctx, "IXAudio2Voice::GetEffectState", this)?;
    Ok(Reply::Return(S_OK))
}

/// IXAudio2Voice::SetEffectParameters — どの組 (0xFFFFFFFF も) でも断る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, EffectIndex, Va, ByteCount, OperationArg)) -> Result<Reply, End>)]
pub(super) fn set_effect_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), EffectIndex(_index), _parameters, ByteCount(_bytes), OperationArg(_set)): (VoiceRef, EffectIndex, Va, ByteCount, OperationArg)) -> Result<Reply, End> {
    voice(ctx, "IXAudio2Voice::SetEffectParameters", this)?;
    Ok(Reply::Return(REFUSED))
}

/// IXAudio2Voice::GetEffectParameters。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, EffectIndex, Va, ByteCount)) -> Result<Reply, End>)]
pub(super) fn get_effect_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), EffectIndex(_index), _out, ByteCount(_bytes)): (VoiceRef, EffectIndex, Va, ByteCount)) -> Result<Reply, End> {
    voice(ctx, "IXAudio2Voice::GetEffectParameters", this)?;
    Ok(Reply::Return(REFUSED))
}
