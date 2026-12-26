//! IXAudio2 の方法のうち、声を作らないもの (参照・知らせの受け手・止める・まとめた変更・測った値)。

use super::args::{EngineRef, ListenerRef, OperationArg};
use sake::win::args::ComObject;
use std::num::NonZeroU32;

use sake::end::End;
use sake::guest::{Va, le_bytes, len32};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{IID_IUNKNOWN, guid, wanted_iid};
use sake::win::state;
use sake_xaudio2_core::engine::{Caller, Idling, OperationSet};
use sake_xaudio2_core::voice::{Listener, VoiceId};

use super::cases::Xaudio2Case;
use super::state::{Generation, Resting, Xaudio2, any_owner, caller, owner, time, relax_clock};
use super::{REFUSED, S_OK, output, service, vtables};

/// IID_IXAudio2 (2.9)。
const IID_IXAUDIO2: [u8; 16] = guid(0x2B02_E3CF, 0x2E0B, 0x4EC3, [0xBE, 0x45, 0x1B, 0x2A, 0x3F, 0xE7, 0x21, 0x0D]);
/// IID_IXAudio2 (2.7)。
pub(super) const IID_IXAUDIO27: [u8; 16] = guid(0x8BCF_1F58, 0x9FE7, 0x4583, [0x8A, 0xC6, 0xE2, 0xAD, 0xC4, 0x65, 0xC8, 0xBB]);
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// 版ごとの IXAudio2 の IID。
pub(super) const fn iid_of(generation: Generation) -> [u8; 16] {
    match generation {
        Generation::Current => IID_IXAUDIO2,
        Generation::Legacy { .. } => IID_IXAUDIO27,
    }
}

/// どの方法も断る操作の組 (XAUDIO2_INVALID_OPSET)。
pub(super) const NO_SET: u32 = 0xFFFF_FFFF;

/// 操作の組の引数 (0 はすぐ)。
pub(super) fn operation_set(set: u32) -> Option<OperationSet> {
    NonZeroU32::new(set).map(OperationSet)
}

/// IXAudio2::QueryInterface — IXAudio2 は同じエンジン、IUnknown はエンジンに一つの別のポインタ。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    let engine = any_owner(ctx, "IXAudio2::QueryInterface", this.0)?;
    let wanted = match wanted_iid(ctx, iid, out)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let generation = ctx.dll().instance(engine)?.generation;
    let found = match wanted {
        IID_IUNKNOWN => unknown_of(ctx, engine)?,
        wanted if wanted == iid_of(generation) => engine,
        _ => return Ok(Reply::Return(E_NOINTERFACE)),
    };
    let held = ctx.dll_mut().instance_mut(engine)?;
    held.refs = held.refs.saturating_add(1);
    Ok(Reply::after(ctx.write_or_raise(out, &found.to_le_bytes())?, Reply::Return(S_OK)))
}

/// エンジンの IUnknown。初めて求められた時に作る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<u32, End>)]
pub(super) fn unknown_of(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<u32, End> {
    if let Some(known) = ctx.dll().instance(engine)?.unknown {
        return Ok(known);
    }
    let interface = match ctx.dll().instance(engine)?.generation {
        Generation::Current => &vtables::IXAUDIO2_UNKNOWN,
        Generation::Legacy { .. } => &super::legacy_vtables::IXAUDIO2_UNKNOWN,
    };
    let made = ctx.com_object(interface)?;
    ctx.dll_mut().unknowns.insert(made, engine);
    ctx.dll_mut().instance_mut(engine)?.unknown = Some(made);
    Ok(made)
}

/// IXAudio2::AddRef。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Xaudio2>, (this,): (ComObject,)) -> Result<Reply, End> {
    let engine = any_owner(ctx, "IXAudio2::AddRef", this.0)?;
    let held = ctx.dll_mut().instance_mut(engine)?;
    held.refs = held.refs.saturating_add(1);
    Ok(Reply::Return(held.refs))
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
    let audio = &ctx.dll().instance(engine)?.engine;
    if audio.made().iter().filter_map(|voice| audio.voice(*voice)).any(|voice| !voice.rack().is_empty()) {
        return Err(unsupported("IXAudio2::Release", Xaudio2Case::EffectEngineRelease));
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

/// IXAudio2::RegisterForCallbacks — 受け手は足した順に呼び、同じものは二度呼ぶ。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, ListenerRef)) -> Result<Reply, End>)]
pub(super) fn register(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), ListenerRef(listener)): (EngineRef, ListenerRef)) -> Result<Reply, End> {
    const API: &str = "IXAudio2::RegisterForCallbacks";
    let engine = owner(ctx, API, this)?;
    if listener == 0 || caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(REFUSED));
    }
    let found = ctx.dll_mut().instance_mut(engine)?;
    if found.engine.idling() == Idling::Stops {
        return Err(unsupported(API, Xaudio2Case::IdleStopListener));
    }
    found.engine.register(Listener(listener));
    service::poke(ctx, engine)?;
    Ok(Reply::Return(S_OK))
}

/// IXAudio2::UnregisterForCallbacks — 知らせの中では何もしない。他は拍の終わりを待ってから消す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, ListenerRef)) -> Result<Reply, End>)]
pub(super) fn unregister(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), ListenerRef(listener)): (EngineRef, ListenerRef)) -> Result<Reply, End> {
    let engine = owner(ctx, "IXAudio2::UnregisterForCallbacks", this)?;
    if caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(S_OK));
    }
    remove_listener(ctx, engine, listener)
}

/// 拍の終わりを待ってから、受け手を消す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, u32) -> Result<Reply, End>)]
pub(super) fn remove_listener(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, listener: u32) -> Result<Reply, End> {
    if let Some(reply) = service::wait_rest(ctx, engine, Resting::Unregister { engine, listener })? {
        return Ok(reply);
    }
    ctx.dll_mut().instance_mut(engine)?.engine.unregister(Listener(listener));
    Ok(Reply::Return(S_OK))
}

/// IXAudio2::StartEngine。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef,)) -> Result<Reply, End>)]
pub(super) fn start_engine(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this),): (EngineRef,)) -> Result<Reply, End> {
    let engine = owner(ctx, "IXAudio2::StartEngine", this)?;
    if caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(REFUSED));
    }
    let now = time(ctx);
    ctx.dll_mut().instance_mut(engine)?.engine.start(now);
    service::poke(ctx, engine)?;
    Ok(Reply::Return(S_OK))
}

/// IXAudio2::StopEngine — 知らせの中では何もしない。他は拍の終わりを待ってから止める。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef,)) -> Result<Reply, End>)]
pub(super) fn stop_engine(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this),): (EngineRef,)) -> Result<Reply, End> {
    let engine = owner(ctx, "IXAudio2::StopEngine", this)?;
    if caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(S_OK));
    }
    halt(ctx, engine)
}

/// 拍の終わりを待ってから、エンジンを止める。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<Reply, End>)]
pub(super) fn halt(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<Reply, End> {
    if let Some(reply) = service::wait_rest(ctx, engine, Resting::Stop { engine })? {
        return Ok(reply);
    }
    let now = time(ctx);
    ctx.dll_mut().instance_mut(engine)?.engine.stop(now);
    Ok(Reply::Return(S_OK))
}

/// IXAudio2::CommitChanges — 組 0 は全ての組。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, OperationArg)) -> Result<Reply, End>)]
pub(super) fn commit(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), OperationArg(set)): (EngineRef, OperationArg)) -> Result<Reply, End> {
    let engine = owner(ctx, "IXAudio2::CommitChanges", this)?;
    if set == NO_SET {
        return Ok(Reply::Return(REFUSED));
    }
    let (from, now) = (caller(ctx, engine)?, time(ctx));
    ctx.dll_mut().instance_mut(engine)?.engine.commit(operation_set(set), from, now);
    service::poke(ctx, engine)?;
    Ok(Reply::Return(S_OK))
}

/// IXAudio2::GetPerformanceData — XAUDIO2_PERFORMANCE_DATA の 64 バイト。計算は仮想の時計を進めないので音の計算の刻みは 0、
/// 全体の刻みは前に尋ねてから進んだ時計の刻み。途切れの数は 0。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, Va)) -> Result<Reply, End>)]
pub(super) fn get_performance_data(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), out): (EngineRef, Va)) -> Result<Reply, End> {
    let engine = owner(ctx, "IXAudio2::GetPerformanceData", this)?;
    if out.get() == 0 {
        return Ok(Reply::Return(S_OK));
    }
    let now = ctx.now();
    let found = ctx.dll().instance(engine)?;
    let census = found.engine.census();
    let ticks = sake::win::calls::time_stamp_count(now).saturating_sub(sake::win::calls::time_stamp_count(found.asked));
    let count = |number: usize| len32(number).ok_or(state("声が多すぎる"));
    let mut bytes = le_bytes(&[0u64, ticks]);
    bytes.extend_from_slice(&le_bytes(&[0, 0, 0, census.latency.0, 0, count(census.active)?, count(census.sources)?, count(census.submixes)?, count(census.active)?, count(census.matrices)?, 0, 0]));
    ctx.dll_mut().instance_mut(engine)?.asked = now;
    Ok(Reply::after(ctx.write_or_raise(out, &bytes)?, Reply::Return(S_OK)))
}

/// IXAudio2::SetDebugConfiguration — 製品の xaudio2_9.dll は記録を出さず、答えも無い。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, Va, Va)) -> Result<Reply, End>)]
pub(super) fn set_debug_configuration(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), _configuration, _reserved): (EngineRef, Va, Va)) -> Result<Reply, End> {
    owner(ctx, "IXAudio2::SetDebugConfiguration", this)?;
    Ok(Reply::Return(S_OK))
}

/// この声へ送る声があるか。
pub(super) fn feeds(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32, voice: u32) -> Result<bool, End> {
    Ok(ctx.dll().instance(engine)?.engine.feeds(VoiceId(voice)))
}
