//! IXAudio2 の方法のうち、状態を書くだけでは済まないもの (最後の Release と、2.7 の作成が使う IUnknown)。

use sake::end::End;
use sake::win::args::ComObject;
use sake_xaudio2_core::control::objects::Object;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_xaudio2_core::engine::Caller;
use sake_xaudio2_core::voice::VoiceId;

use super::cases::Xaudio2Case;
use super::state::{interface_of, Generation, Resting, Xaudio2, any_owner, caller, relax_clock};
use super::{output, service};

/// エンジンの IUnknown。初めて求められた時に作る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<u32, End>)]
pub(super) fn unknown_of(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<u32, End> {
    if let Some(known) = ctx.dll().instance(engine)?.unknown {
        return Ok(known);
    }
    let legacy = ctx.dll().instance(engine)?.generation != Generation::Current;
    let interface = interface_of(Object::Unknown { legacy });
    let made = ctx.com_object(interface)?;
    ctx.dll_mut().unknowns.insert(made, engine);
    ctx.dll_mut().instance_mut(engine)?.unknown = Some(made);
    Ok(made)
}

/// IXAudio2::Release — 0 になれば、拍の終わりを待ってから、残る声も鳴らすスレッドも片付ける。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Xaudio2>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IXAudio2::Release";
    let engine = any_owner(ctx, API, this.0)?;
    let held = ctx.dll_mut().instance_mut(engine)?;
    if held.refs > 1 {
        held.refs = held.refs.saturating_sub(1);
        return Ok(Reply::Return(held.refs));
    }
    if caller(ctx, engine)? == Caller::Sound {
        return Err(unsupported(API, Xaudio2Case::LastReleaseInCallback));
    }
    drop_engine(ctx, engine)
}

/// 最後の Release: 拍の終わりを待ってから、残る声も鳴らすスレッドも片付ける。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<Reply, End>)]
pub(super) fn drop_engine(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<Reply, End> {
    if let Some(reply) = service::wait_rest(ctx, engine, Resting::Release { engine })? {
        return Ok(reply);
    }
    if !ctx.dll().instance(engine)?.engine.leaving().unlocks.is_empty() {
        return super::chain::dissolve(ctx, engine);
    }
    let mut gone = ctx.dll_mut().engines.remove(&engine).ok_or(state("XAudio2 のエンジンが無い"))?;
    if gone.engine.master().is_some() {
        relax_clock(ctx)?;
    }
    for voice in gone.engine.made().to_vec() {
        if let Some(mut heard) = gone.heard.remove(&voice.0) {
            output::close(&mut heard, ctx.env(), sake::host::SoundStream(voice.0));
        }
        ctx.dll_mut().voices.remove(&voice.0);
        ctx.free_com_object(voice.0)?;
    }
    if let Some(unknown) = gone.unknown {
        ctx.dll_mut().unknowns.remove(&unknown);
        ctx.free_com_object(unknown)?;
    }
    ctx.free_com_object(engine)?;
    let ending = gone.service.and_then(|thread| ctx.dll_mut().services.get_mut(&thread)).map(|service| {
        service.engine = None;
        service.wake
    });
    if let Some(wake) = ending {
        ctx.raise_signal(wake)?;
    }
    Ok(Reply::Return(0))
}

/// この声へ送る声があるか。
pub(super) fn feeds(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32, voice: u32) -> Result<bool, End> {
    Ok(ctx.dll().instance(engine)?.engine.feeds(VoiceId(voice)))
}
