//! 声を作る IXAudio2 の方法。引数の確かめと読み取りは `sake_xaudio2_core::making` が行い、ここは区画と効果の列を作る。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::Interface;
use sake::win::state;
use sake::win::step::halted;
use sake_winapi::step::Halt;
use sake_xaudio2_core::control::Controlling;
use sake_xaudio2_core::effects::Leaving;
use sake_xaudio2_core::making::{self, LegacyMasteringArgs, MasteringArgs, Plan, Planned, SourceArgs, SubmixArgs};
use sake_xaudio2_core::voice::{Kind, Voice, VoiceId};

use super::cases::Xaudio2Case;
use super::chain::{self, After};
use super::state::{Generation, Xaudio2, controlling, sharpen_clock, time};
use super::{S_OK, effects, legacy_vtables, service, vtables};
use sake::win::api::unsupported;

/// IXAudio2::CreateSourceVoice。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, SourceArgs) -> Result<Reply, End>)]
pub(super) fn create_source_voice(ctx: &mut Ctx<'_, '_, Xaudio2>, args: SourceArgs) -> Result<Reply, End> {
    make(ctx, "IXAudio2::CreateSourceVoice", |calls| making::source(calls, args))
}

/// IXAudio2::CreateSubmixVoice。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, SubmixArgs) -> Result<Reply, End>)]
pub(super) fn create_submix_voice(ctx: &mut Ctx<'_, '_, Xaudio2>, args: SubmixArgs) -> Result<Reply, End> {
    make(ctx, "IXAudio2::CreateSubmixVoice", |calls| making::submix(calls, args))
}

/// IXAudio2::CreateMasteringVoice。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, MasteringArgs) -> Result<Reply, End>)]
pub(super) fn create_mastering_voice(ctx: &mut Ctx<'_, '_, Xaudio2>, args: MasteringArgs) -> Result<Reply, End> {
    make(ctx, "IXAudio2::CreateMasteringVoice", |calls| making::mastering(calls, args))
}

/// IXAudio2::CreateMasteringVoice (2.7)。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, LegacyMasteringArgs) -> Result<Reply, End>)]
pub(super) fn create_mastering_voice_legacy(ctx: &mut Ctx<'_, '_, Xaudio2>, args: LegacyMasteringArgs) -> Result<Reply, End> {
    make(ctx, "IXAudio2::CreateMasteringVoice", |calls| making::mastering_legacy(calls, args))
}

/// `plan` の決めた通りに、答えるか声を作る。
fn make(ctx: &mut Ctx<'_, '_, Xaudio2>, api: &'static str, plan: impl FnOnce(Controlling<'_>) -> Result<Plan, Halt>) -> Result<Reply, End> {
    let at = ctx.at();
    let planned = match plan(controlling(ctx)) {
        Ok(Plan::Answer(answer)) => return Ok(Reply::Return(answer)),
        Ok(Plan::Make(planned)) => planned,
        Err(halt) => return halted(api, at, halt),
    };
    finish_voice(ctx, api, planned)
}

/// 版と声の種類の仮想関数の表。
fn interface_for(generation: Generation, kind: &Kind) -> &'static Interface {
    match (generation, kind) {
        (Generation::Current, Kind::Source(_)) => &vtables::IXAUDIO2SOURCEVOICE,
        (Generation::Current, Kind::Submix { .. }) => &vtables::IXAUDIO2SUBMIXVOICE,
        (Generation::Current, Kind::Master) => &vtables::IXAUDIO2MASTERINGVOICE,
        (Generation::Legacy { .. }, Kind::Source(_)) => &legacy_vtables::IXAUDIO2SOURCEVOICE,
        (Generation::Legacy { .. }, Kind::Submix { .. }) => &legacy_vtables::IXAUDIO2SUBMIXVOICE,
        (Generation::Legacy { .. }, Kind::Master) => &legacy_vtables::IXAUDIO2MASTERINGVOICE,
    }
}

/// 声を作って出力先に書き、覚える。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, Va, &Interface, Voice) -> Result<Result<u32, Reply>, End>)]
fn keep(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, out: Va, interface: &'static Interface, voice: Voice) -> Result<Result<u32, Reply>, End> {
    let made = ctx.com_object(interface)?;
    if let Err(reply) = ctx.write_or_raise(out, &made.to_le_bytes())? {
        return Ok(Err(reply));
    }
    let now = time(ctx);
    ctx.dll_mut().voices.insert(made, engine);
    ctx.dll_mut().instance_mut(engine)?.engine.add(VoiceId(made), voice, now);
    Ok(Ok(made))
}

/// 主の声を足した後に、時計を細かくし、鳴らすスレッドを用意する。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<(), End>)]
pub(super) fn mastered(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<(), End> {
    sharpen_clock(ctx)?;
    if ctx.dll().instance(engine)?.service.is_none() {
        begin_service(ctx, engine)?;
    }
    service::poke(ctx, engine)
}

/// エンジン `engine` を鳴らすスレッドを、音の通知の入口 (winmm・dsound と同じ入口) から作って覚える。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<(), End>)]
fn begin_service(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<(), End> {
    let (win, env) = ctx.whole();
    let gate = sake::win::Windows::wave_service_gate();
    let (thread, wake) = win.start_service(env, sake::guest::Va::new(gate), engine)?;
    let process = ctx.process();
    let rested = sake::end::or_limit(ctx.env().kernel.create_object(process, kome::SignalSpec::new(kome::SignalMode::Keep, 1)))?.map_err(End::Limit)?;
    ctx.dll_mut().services.insert(thread, super::state::Service { engine: Some(engine), wake, rested });
    ctx.dll_mut().engines.get_mut(&engine).ok_or(state("XAudio2 のエンジンが無い"))?.service = Some(thread);
    Ok(())
}

/// 決めた声を作る。効果の列があれば、先に列を作る。
fn finish_voice(ctx: &mut Ctx<'_, '_, Xaudio2>, api: &'static str, Planned { engine, out, chain, voice }: Planned) -> Result<Reply, End> {
    let interface = interface_for(ctx.dll().instance(engine)?.generation, voice.kind());
    if chain.get() == 0 {
        let main = matches!(voice.kind(), Kind::Master);
        if let Err(reply) = keep(ctx, engine, out, interface, *voice)? {
            return Ok(reply);
        }
        if main {
            mastered(ctx, engine)?;
        }
        return Ok(Reply::Return(S_OK));
    }
    effects::supported(ctx, api, engine)?;
    let listed = match chain::listed(ctx, api, chain, voice.channels().count())? {
        Ok(listed) => listed.ok_or(unsupported(api, Xaudio2Case::EffectAnswer))?,
        Err(reply) => return Ok(reply),
    };
    let made = ctx.com_object(interface)?;
    let after = After::Create { out: out.get(), voice };
    chain::start(ctx, (engine, made), (Leaving::Replaced, Vec::new()), Some(listed), after)
}
