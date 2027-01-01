//! 声とエンジンを作って片付ける方法 (`sake_xaudio2_core::lifecycle`) の頼みを果たす: 拍の終わりの待ち、作業場、ゲストの呼び出し、
//! COM の区画、鳴らすスレッド、時計、音の流れ。

use core::fmt::Debug;

use sake::end::End;
use sake::host::{Output, Sound, SoundStream};
use sake::win::Windows;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::Interface;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_winapi::invoke::Invoke;
use sake_xaudio2_core::lifecycle::{Deed, Face, Got, Living, Want};

use super::cases::Xaudio2Case;
use super::state::{Xaudio2, relax_clock, sharpen_clock, time};
use super::{legacy_vtables, vtables};

/// 声とエンジンを作って片付ける方法の借りるもの。
pub(super) fn living<'a>(ctx: &'a mut Ctx<'_, '_, Xaudio2>) -> Living<'a> {
    let (process, now, thread) = (ctx.process(), time(ctx), ctx.thread());
    let (dll, _, env) = ctx.parts();
    Living { guest: Guest::new(env, process), audio: dll, now, thread }
}

/// 版と声の種類の仮想関数の表。
const fn interface_for(face: Face, legacy: bool) -> &'static Interface {
    match (face, legacy) {
        (Face::Source, false) => &vtables::IXAUDIO2SOURCEVOICE,
        (Face::Submix, false) => &vtables::IXAUDIO2SUBMIXVOICE,
        (Face::Master, false) => &vtables::IXAUDIO2MASTERINGVOICE,
        (Face::Source, true) => &legacy_vtables::IXAUDIO2SOURCEVOICE,
        (Face::Submix, true) => &legacy_vtables::IXAUDIO2SUBMIXVOICE,
        (Face::Master, true) => &legacy_vtables::IXAUDIO2MASTERINGVOICE,
    }
}

/// 返事の無い頼みを順に行う。
fn perform(ctx: &mut Ctx<'_, '_, Xaudio2>, deeds: Vec<Deed>) -> Result<(), End> {
    for deed in deeds {
        match deed {
            Deed::Free(object) => ctx.free_com_object(object)?,
            Deed::Return(block) => ctx.heap_return(block, "XAudio2 の作業場")?,
            Deed::Properties(block) => {
                if !ctx.heap_free(block) {
                    return Err(unsupported("IXAPO::GetRegistrationProperties", Xaudio2Case::PropertiesBlock));
                }
            }
            Deed::Raise(signal) => ctx.raise_signal(signal)?,
            Deed::Sharpen => sharpen_clock(ctx)?,
            Deed::Relax => relax_clock(ctx)?,
            Deed::Close(voice) => ctx.env().outputs.push(Output::Sound(Sound::Close { stream: SoundStream(voice) })),
        }
    }
    Ok(())
}

/// エンジン `engine` を鳴らすスレッドを、音の通知の入口 (winmm・dsound と同じ入口) から作る。
fn begin_service(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<Got, End> {
    let (win, env) = ctx.whole();
    let gate = Windows::wave_service_gate();
    let (thread, wake) = win.start_service(env, sake::guest::Va::new(gate), engine)?;
    let process = ctx.process();
    let rested = sake::end::or_limit(ctx.env().kernel.create_object(process, kome::SignalSpec::new(kome::SignalMode::Keep, 1)))?.map_err(End::Limit)?;
    Ok(Got::Started { thread, wake, rested })
}

impl Carry<Xaudio2> for Want {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Xaudio2>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        let got = match self {
            Self::Rest(rest) => {
                return Ok(match rest.carry(ctx, keep)? {
                    Carried::Now(woken, keep) => Carried::Now(Got::Woken(woken), keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
            Self::Invoke(invoke) => {
                return Ok(match <Invoke as Carry<Xaudio2>>::carry(invoke, ctx, keep)? {
                    Carried::Now(returned, keep) => Carried::Now(Got::Returned(returned.value), keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
            Self::Scratch(size) => Got::Scratch(ctx.heap_alloc_zeroed(size)?),
            Self::Make { face, legacy } => Got::Made(ctx.com_object(interface_for(face, legacy))?),
            Self::Start { before, engine } => {
                perform(ctx, before)?;
                begin_service(ctx, engine)?
            }
            Self::Deeds(deeds) => {
                perform(ctx, deeds)?;
                Got::Done
            }
        };
        Ok(Carried::Now(got, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Got, End> {
        match arrived {
            Arrived::Returned(value, _) => Ok(Got::Returned(value)),
            Arrived::Woken(woken) => Ok(Got::Woken(woken)),
            Arrived::Long(..) | Arrived::Whole(_) => Err(state("XAudio2 の頼みと違う知らせ")),
        }
    }
}
