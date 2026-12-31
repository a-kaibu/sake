//! どの種類の声にもある IXAudio2Voice の方法。

use sake_xaudio2_core::args::VoiceRef;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_xaudio2_core::engine::Caller;
use sake_xaudio2_core::voice::{Kind, VoiceId};

use super::chain::{self, After};
use sake_xaudio2_core::effects::Leaving;
use super::making::{NO_SRC, sends_at};
use super::state::{Resting, Xaudio2, caller, time, voice, relax_clock};
use super::{REFUSED, S_OK, output, service};
use sake_xaudio2_core::engine::Sender;
use sake_xaudio2_core::format::Speakers;

/// `bytes` を `out` へ書いて戻る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Va, &[u8]) -> Result<Reply, End>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, Xaudio2>, out: Va, bytes: &[u8]) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(out, bytes)?, Reply::Return(S_OK)))
}

/// IXAudio2Voice::SetOutputVoices — 行列とフィルタは、同じ送り先でも初めに戻る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn set_output_voices(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), list): (VoiceRef, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2Voice::SetOutputVoices";
    let (engine, found) = voice(ctx, API, this)?;
    let (stage, speakers) = match found.kind() {
        Kind::Source(source) => (None, source.format().speakers()),
        Kind::Submix { stage } => (Some(*stage), Speakers::Usual),
        Kind::Master => return Ok(Reply::Return(REFUSED)),
    };
    let fixed = (found.source().is_some() && found.flags() & NO_SRC != 0).then_some(found.rate());
    let sender = Sender { stage, channels: found.channels(), speakers, fixed };
    if caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(REFUSED));
    }
    match sends_at(ctx, API, list, engine, sender)? {
        Ok(sends) => {
            let now = time(ctx);
            ctx.dll_mut().instance_mut(engine)?.engine.set_sends(VoiceId(this), sends, now);
            Ok(Reply::Return(S_OK))
        }
        Err(reply) => Ok(reply),
    }
}

/// IXAudio2Voice::DestroyVoice — 知らせの中か、この声へ送る声が残っていれば何もしない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef,)) -> Result<Reply, End>)]
pub(super) fn destroy_voice(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this),): (VoiceRef,)) -> Result<Reply, End> {
    let (engine, _) = voice(ctx, "IXAudio2Voice::DestroyVoice", this)?;
    if super::engine::feeds(ctx, engine, this)? || caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(S_OK));
    }
    destroy(ctx, engine, this)
}

/// 拍の終わりを待ってから、知らせを出さずに声を片付ける。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, u32) -> Result<Reply, End>)]
pub(super) fn destroy(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, this: u32) -> Result<Reply, End> {
    if let Some(reply) = service::wait_rest(ctx, engine, Resting::Destroy { engine, voice: this })? {
        return Ok(reply);
    }
    let effects = chain::opened(ctx, engine, this)?;
    if !effects.is_empty() {
        let main = ctx.dll().instance(engine)?.engine.master() == Some(VoiceId(this));
        let leaving = if main { Leaving::MasterDestroyed } else { Leaving::Replaced };
        return chain::start(ctx, (engine, this), (leaving, effects), None, After::Destroy);
    }
    let instance = ctx.dll_mut().instance_mut(engine)?;
    let gone = instance.engine.remove(VoiceId(this)).ok_or(state("XAudio2 の声が無い"))?;
    if let Some(mut heard) = instance.heard.remove(&this) {
        output::close(&mut heard, ctx.env(), sake::host::SoundStream(this));
    }
    ctx.dll_mut().voices.remove(&this);
    ctx.free_com_object(this)?;
    if matches!(gone.kind(), Kind::Master) {
        relax_clock(ctx)?;
    }
    Ok(Reply::Return(S_OK))
}
