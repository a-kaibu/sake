//! 主の声を作る。

use sake_xaudio2_core::args::{ChannelCount, DeviceIndex, EngineRef, SampleRate, StreamCategory, VoiceFlags};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::Interface;
use sake::win::state;
use sake_xaudio2_core::units::{Channels, Rate};
use sake_xaudio2_core::voice::{Kind, Voice};
use super::super::cases::Xaudio2Case;
use super::super::state::{Generation, Xaudio2, caller, owner, sharpen_clock};
use super::super::{REFUSED, S_OK, service, vtables};
use sake_xaudio2_core::engine::Caller;
use super::*;

/// 主の声の GetVoiceDetails の旗。
pub(super) const MASTER_FLAGS: u32 = 0x2_0000;

/// 主の声の、0 で頼んだ時のチャンネルの数と周波数 (仮想の終端の混ぜる形式)。
pub(super) const DEFAULT_OUT: (u32, u32) = (2, 48_000);

/// IXAudio2::CreateMasteringVoice。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, Va, ChannelCount, SampleRate, VoiceFlags, Va, Va, StreamCategory)) -> Result<Reply, End>)]
pub(crate) fn create_mastering_voice(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), out, ChannelCount(channels), SampleRate(rate), VoiceFlags(flags), device, chain, StreamCategory(category)): (EngineRef, Va, ChannelCount, SampleRate, VoiceFlags, Va, Va, StreamCategory)) -> Result<Reply, End> {
    const API: &str = "IXAudio2::CreateMasteringVoice";
    let engine = owner(ctx, API, this)?;
    let taken = ctx.dll().instance(engine)?.engine.master().is_some();
    let Some(wanted) = asked(channels, rate).filter(|_| caller(ctx, engine) == Ok(Caller::Other) && !taken && out.get() != 0 && flags == 0) else {
        return Ok(Reply::Return(REFUSED));
    };
    if category >= CATEGORIES {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if device.get() != 0 {
        let first = match ctx.read_or_raise::<[u8; 2]>(device)? {
            Ok(first) => first,
            Err(reply) => return Ok(reply),
        };
        // 終端の番号は波括弧で始まる。他の文字列は、どの終端も指さない。
        return if first == [b'{', 0] { Err(unsupported(API, Xaudio2Case::NamedDevice)) } else { Ok(Reply::Return(E_INVALIDARG)) };
    }
    if chain.get() == 0 {
        return master(ctx, engine, out, wanted);
    }
    let (voice, interface) = master_voice(ctx, engine, wanted)?;
    finish_voice(ctx, API, (engine, out, chain), interface, voice)
}

/// IXAudio2::CreateMasteringVoice (2.7) — 出力先は文字列でなく装置の番号で、装置は一つ。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, Va, ChannelCount, SampleRate, VoiceFlags, DeviceIndex, Va)) -> Result<Reply, End>)]
pub(crate) fn create_mastering_voice_legacy(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), out, ChannelCount(channels), SampleRate(rate), VoiceFlags(flags), DeviceIndex(index), chain): (EngineRef, Va, ChannelCount, SampleRate, VoiceFlags, DeviceIndex, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2::CreateMasteringVoice";
    let engine = owner(ctx, API, this)?;
    if flags != 0 {
        return Err(unsupported(API, Xaudio2Case::LegacyMasterFlags));
    }
    if ctx.dll().instance(engine)?.engine.master().is_some() {
        return Err(unsupported(API, Xaudio2Case::SecondMaster));
    }
    let Some(wanted) = asked(channels, rate).filter(|_| caller(ctx, engine) == Ok(Caller::Other) && out.get() != 0 && index == 0) else {
        return Ok(Reply::Return(REFUSED));
    };
    if chain.get() != 0 {
        return Err(unsupported(API, Xaudio2Case::LegacyEffect));
    }
    master(ctx, engine, out, wanted)
}

/// 頼まれたチャンネルの数と周波数 (0 は仮想の終端の形式)。受けなければ `None`。
pub(super) fn asked(channels: u32, rate: u32) -> Option<(Channels, Rate)> {
    let channels = Channels::new(if channels == 0 { DEFAULT_OUT.0 } else { channels });
    let rate = Rate::new(if rate == 0 { DEFAULT_OUT.1 } else { rate });
    channels.zip(rate)
}

/// 受けた主の声を作り、鳴らすスレッドを用意する。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, Va, (Channels, Rate)) -> Result<Reply, End>)]
pub(super) fn master(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, out: Va, wanted: (Channels, Rate)) -> Result<Reply, End> {
    let (voice, interface) = master_voice(ctx, engine, wanted)?;
    if let Err(reply) = keep(ctx, engine, out, interface, voice)? {
        return Ok(reply);
    }
    mastered(ctx, engine)?;
    Ok(Reply::Return(S_OK))
}

/// 受けた形式の主の声と、その表。
#[flux_rs::spec(fn(&Ctx<Xaudio2>, u32, (Channels, Rate)) -> Result<(Voice, &Interface), End>)]
pub(super) fn master_voice(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32, (channels, rate): (Channels, Rate)) -> Result<(Voice, &'static Interface), End> {
    let instance = ctx.dll().instance(engine)?;
    let rate = instance.engine.quantum().rate(rate);
    let (flags, interface) = match instance.generation {
        Generation::Current => (MASTER_FLAGS, &vtables::IXAUDIO2MASTERINGVOICE),
        Generation::Legacy { .. } => (0, &super::super::legacy_vtables::IXAUDIO2MASTERINGVOICE),
    };
    Ok((Voice::new(flags, channels, rate, Vec::new(), Kind::Master), interface))
}

/// 主の声を足した後に、時計を細かくし、鳴らすスレッドを用意する。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<(), End>)]
pub(crate) fn mastered(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<(), End> {
    sharpen_clock(ctx)?;
    if ctx.dll().instance(engine)?.service.is_none() {
        begin_service(ctx, engine)?;
    }
    service::poke(ctx, engine)
}

/// エンジン `engine` を鳴らすスレッドを、音の通知の入口 (winmm・dsound と同じ入口) から作って覚える。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<(), End>)]
pub(super) fn begin_service(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<(), End> {
    let (win, env) = ctx.whole();
    let gate = sake::win::Windows::wave_service_gate();
    let (thread, wake) = win.start_service(env, sake::guest::Va::new(gate), engine)?;
    let process = ctx.process();
    let rested = sake::end::or_limit(ctx.env().kernel.create_object(process, kome::SignalSpec::new(kome::SignalMode::Keep, 1)))?.map_err(End::Limit)?;
    ctx.dll_mut().services.insert(thread, super::super::state::Service { engine: Some(engine), wake, rested });
    ctx.dll_mut().engines.get_mut(&engine).ok_or(state("XAudio2 のエンジンが無い"))?.service = Some(thread);
    Ok(())
}
