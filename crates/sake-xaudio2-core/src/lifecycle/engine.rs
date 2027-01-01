//! IXAudio2 の最後の Release と、鳴らすスレッドを起こすこと。

use sake_core::end::Broken;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Halt, Step};

use super::{Begin, Deed, LifeCase, Living, Next, Stepped, Want, answer, chain, end};
use crate::control::engine::any_owner;
use crate::control::resting::rest;
use crate::control::caller;
use crate::engine::Caller;

/// IXAudio2::Release。0 になれば、拍の終わりを待ってから、残る声も鳴らすスレッドも片付ける。
pub struct Release;

impl Begin for Release {
    type Args = (ComObject,);

    fn begin(living: &mut Living<'_>, (this,): (ComObject,)) -> Stepped {
        let engine = any_owner(&living.audio.engines, &living.audio.unknowns, this.0).map_err(|case| Halt::Refused(case.into()))?;
        let held = living.instance(engine)?;
        if held.refs > 1 {
            held.refs = held.refs.saturating_sub(1);
            return Ok(answer(held.refs));
        }
        if caller(&mut living.controlling(), engine)? == Caller::Sound {
            return Err(Halt::Refused(LifeCase::LastReleaseInCallback.into()));
        }
        drop_engine(living, engine)
    }
}

/// 眠っている鳴らすスレッドに、することができていれば、起こす頼み。
pub(super) fn poke(living: &mut Living<'_>, engine: u32) -> Result<Option<Deed>, Halt> {
    let now = living.now;
    let held = living.instance(engine)?;
    if !held.engine.poke(now) {
        return Ok(None);
    }
    let thread = held.service.ok_or(Halt::Broken(Broken::State("眠るスレッドが無い")))?;
    let service = living.audio.services.get(&thread).ok_or(Halt::Broken(Broken::State("眠るスレッドの控えが無い")))?;
    Ok(Some(Deed::Raise(service.wake)))
}

/// 最後の Release: 拍の終わりを待ってから、残る声も鳴らすスレッドも片付ける。
pub(super) fn drop_engine(living: &mut Living<'_>, engine: u32) -> Stepped {
    if let Some(wait) = rest(&mut living.controlling(), engine)? {
        return Ok(Step::Ask(Want::Rest(wait), Next::Release { engine }));
    }
    if !living.instance(engine)?.engine.leaving().unlocks.is_empty() {
        return chain::dissolve(living, engine);
    }
    let mut gone = living.audio.engines.remove(&engine).ok_or(Halt::Broken(Broken::State("XAudio2 のエンジンが無い")))?;
    let mut deeds = Vec::new();
    if gone.engine.master().is_some() {
        deeds.push(Deed::Relax);
    }
    for voice in gone.engine.made().to_vec() {
        if gone.heard.remove(&voice.0).is_some_and(|heard| heard.open.is_some()) {
            deeds.push(Deed::Close(voice.0));
        }
        living.audio.voices.remove(&voice.0);
        deeds.push(Deed::Free(voice.0));
    }
    if let Some(unknown) = gone.unknown {
        living.audio.unknowns.remove(&unknown);
        deeds.push(Deed::Free(unknown));
    }
    deeds.push(Deed::Free(engine));
    let ending = gone.service.and_then(|thread| living.audio.services.get_mut(&thread)).map(|service| {
        service.engine = None;
        service.wake
    });
    deeds.extend(ending.map(Deed::Raise));
    end(deeds, 0)
}
