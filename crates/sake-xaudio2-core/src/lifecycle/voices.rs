//! 声を作る方法、SetEffectChain、DestroyVoice。

use kome::{ObjectId, ThreadId};
use sake_core::end::Broken;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Step};

use super::{Begin, Deed, Face, LifeCase, Living, Next, Stepped, Want, answer, chain, end, engine};
use crate::args::VoiceRef;
use crate::building::{After, Listed, Reading, listed};
use crate::control::resting::rest;
use crate::control::{REFUSED, S_OK, caller, found};
use crate::effects::Leaving;
use crate::engine::Caller;
use crate::making::{self, LegacyMasteringArgs, MasteringArgs, Plan, Planned, SourceArgs, SubmixArgs};
use crate::rack::Rack;
use crate::state::{Generation, Service};
use crate::voice::{Kind, Voice, VoiceId};

/// IXAudio2::CreateSourceVoice。
pub struct CreateSource;

impl Begin for CreateSource {
    type Args = SourceArgs;

    fn begin(living: &mut Living<'_>, args: SourceArgs) -> Stepped {
        let plan = making::source(living.controlling(), args)?;
        create(living, plan)
    }
}

/// IXAudio2::CreateSubmixVoice。
pub struct CreateSubmix;

impl Begin for CreateSubmix {
    type Args = SubmixArgs;

    fn begin(living: &mut Living<'_>, args: SubmixArgs) -> Stepped {
        let plan = making::submix(living.controlling(), args)?;
        create(living, plan)
    }
}

/// IXAudio2::CreateMasteringVoice。
pub struct CreateMastering;

impl Begin for CreateMastering {
    type Args = MasteringArgs;

    fn begin(living: &mut Living<'_>, args: MasteringArgs) -> Stepped {
        let plan = making::mastering(living.controlling(), args)?;
        create(living, plan)
    }
}

/// IXAudio2::CreateMasteringVoice (2.7)。
pub struct CreateMasteringLegacy;

impl Begin for CreateMasteringLegacy {
    type Args = LegacyMasteringArgs;

    fn begin(living: &mut Living<'_>, args: LegacyMasteringArgs) -> Stepped {
        let plan = making::mastering_legacy(living.controlling(), args)?;
        create(living, plan)
    }
}

/// 作る声の区画の種類。
const fn face_of(kind: &Kind) -> Face {
    match kind {
        Kind::Source(_) => Face::Source,
        Kind::Submix { .. } => Face::Submix,
        Kind::Master => Face::Master,
    }
}

/// エンジン `engine` が 2.7 か。
fn legacy(living: &mut Living<'_>, engine: u32) -> Result<bool, Halt> {
    Ok(living.instance(engine)?.generation != Generation::Current)
}

/// 効果を扱わないエンジン (2.7) なら止める。
fn supported(living: &mut Living<'_>, engine: u32) -> Result<(), Halt> {
    if legacy(living, engine)? { Err(Halt::Refused(LifeCase::LegacyEffect.into())) } else { Ok(()) }
}

/// 決めた計画の通りに、答えるか声の区画を作る。効果の列があれば、先に読む。
fn create(living: &mut Living<'_>, plan: Plan) -> Stepped {
    let Planned { engine, out, chain: list, voice } = match plan {
        Plan::Answer(value) => return Ok(answer(value)),
        Plan::Make(planned) => planned,
    };
    let want = Want::Make { face: face_of(voice.kind()), legacy: legacy(living, engine)? };
    if list.get() == 0 {
        return Ok(Step::Ask(want, Next::Made { engine, out: out.get(), voice }));
    }
    supported(living, engine)?;
    let listed = match listed(living.guest.reborrow(), &living.audio.meters, list, voice.channels().count())? {
        Reading::Empty => return Err(Halt::Refused(LifeCase::EffectAnswer.into())),
        Reading::Refused => return Ok(answer(REFUSED)),
        Reading::Chain(listed) => listed,
    };
    Ok(Step::Ask(want, Next::Chained { engine, out: out.get(), voice, listed }))
}

/// 効果の無い声の区画 `made` ができた。
pub(super) fn made(living: &mut Living<'_>, (engine, made): (u32, u32), out: u32, voice: Voice) -> Stepped {
    keep(living, (engine, made), Va::new(out), voice, None, Vec::new())
}

/// 効果のある声の区画 `made` ができた: 効果の列を組む。
pub(super) fn chained(living: &mut Living<'_>, (engine, made): (u32, u32), out: u32, voice: Box<Voice>, listed: Listed) -> Stepped {
    chain::start(living, (engine, made), (Leaving::Replaced, Vec::new()), Some(listed), After::Create { out, voice })
}

/// 声を出力先に書いて覚える。主の声なら、時計を細かくし、鳴らすスレッドを用意する。
pub(super) fn keep(living: &mut Living<'_>, (engine, made): (u32, u32), out: Va, voice: Voice, rack: Option<Rack>, mut deeds: Vec<Deed>) -> Stepped {
    living.guest.write_words(out, &[made])?;
    let (now, main) = (living.now, matches!(voice.kind(), Kind::Master));
    living.audio.voices.insert(made, engine);
    let audio = &mut living.instance(engine)?.engine;
    audio.add(VoiceId(made), voice, now);
    let seated = rack.is_some();
    if let Some(rack) = rack {
        audio.seat(VoiceId(made), rack);
    }
    if main {
        deeds.push(Deed::Sharpen);
        if living.instance(engine)?.service.is_none() {
            return Ok(Step::Ask(Want::Start { before: deeds, engine }, Next::Started { engine }));
        }
    }
    // 効果のある声は、鳴らすスレッドを起こして列を使わせる。
    if main || seated {
        deeds.extend(engine::poke(living, engine)?);
    }
    end(deeds, S_OK)
}

/// 主の声の鳴らすスレッドができた。
pub(super) fn started(living: &mut Living<'_>, engine: u32, thread: ThreadId, wake: ObjectId, rested: ObjectId) -> Stepped {
    living.audio.services.insert(thread, Service { engine: Some(engine), wake, rested });
    living.instance(engine)?.service = Some(thread);
    end(engine::poke(living, engine)?.into_iter().collect(), S_OK)
}

/// IXAudio2Voice::SetEffectChain。NULL は効果を外して S_OK。数が 0 の列と知らせの中は断る。
pub struct SetEffectChain;

impl Begin for SetEffectChain {
    type Args = (VoiceRef, Va);

    fn begin(living: &mut Living<'_>, (VoiceRef(this), list): (VoiceRef, Va)) -> Stepped {
        let (engine, voice) = found(&living.audio.engines, &living.audio.voices, this)?;
        let channels = voice.channels().count();
        if caller(&mut living.controlling(), engine)? == Caller::Sound {
            return Ok(answer(REFUSED));
        }
        let old = chain::opened(living, engine, this)?;
        if list.get() == 0 {
            if old.is_empty() {
                return Ok(answer(S_OK));
            }
            return chain::start(living, (engine, this), (Leaving::Replaced, old), None, After::Set);
        }
        supported(living, engine)?;
        match listed(living.guest.reborrow(), &living.audio.meters, list, channels)? {
            Reading::Empty | Reading::Refused => Ok(answer(REFUSED)),
            Reading::Chain(listed) => chain::start(living, (engine, this), (Leaving::Replaced, old), Some(listed), After::Set),
        }
    }
}

/// IXAudio2Voice::DestroyVoice。知らせの中か、この声へ送る声が残っていれば何もしない。
pub struct DestroyVoice;

impl Begin for DestroyVoice {
    type Args = (VoiceRef,);

    fn begin(living: &mut Living<'_>, (VoiceRef(this),): (VoiceRef,)) -> Stepped {
        let (engine, _) = found(&living.audio.engines, &living.audio.voices, this)?;
        if living.instance(engine)?.engine.feeds(VoiceId(this)) || caller(&mut living.controlling(), engine)? == Caller::Sound {
            return Ok(answer(S_OK));
        }
        destroy(living, engine, this)
    }
}

/// 拍の終わりを待ってから、知らせを出さずに声を片付ける。
pub(super) fn destroy(living: &mut Living<'_>, engine: u32, this: u32) -> Stepped {
    if let Some(wait) = rest(&mut living.controlling(), engine)? {
        return Ok(Step::Ask(Want::Rest(wait), Next::Destroy { engine, voice: this }));
    }
    let effects = chain::opened(living, engine, this)?;
    if !effects.is_empty() {
        let main = living.instance(engine)?.engine.master() == Some(VoiceId(this));
        let leaving = if main { Leaving::MasterDestroyed } else { Leaving::Replaced };
        return chain::start(living, (engine, this), (leaving, effects), None, After::Destroy);
    }
    let instance = living.instance(engine)?;
    let gone = instance.engine.remove(VoiceId(this)).ok_or(Halt::Broken(Broken::State("XAudio2 の声が無い")))?;
    let mut deeds = Vec::new();
    if instance.heard.remove(&this).is_some_and(|heard| heard.open.is_some()) {
        deeds.push(Deed::Close(this));
    }
    living.audio.voices.remove(&this);
    deeds.push(Deed::Free(this));
    if matches!(gone.kind(), Kind::Master) {
        deeds.push(Deed::Relax);
    }
    end(deeds, S_OK)
}
