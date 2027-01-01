//! 声の効果の列 (XAPO) を組み外しする進み。呼ぶ順は [`crate::effects`]、呼び出しの引数は [`crate::building`] が決める。

use sake_core::end::Broken;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Halt, Step};

use super::{Deed, LifeCase, Living, Next, Stepped, Want, engine, end, voices};
use crate::building::{After, Build, Listed, SCRATCH, answered, effect_rate, frames_at, prepare, rack_after};
use crate::control::resting::rest;
use crate::control::{REFUSED, S_OK, method};
use crate::effects::{Call, Change, Done, Leaving, Opened, Step as Order};
use crate::engine::Departing;
use crate::rack::Rack;
use crate::units::Channels;
use crate::voice::VoiceId;
use crate::xapo::Block;

/// 声 `this` の効果の列の持つ参照。
pub(super) fn opened(living: &mut Living<'_>, engine: u32, this: u32) -> Result<Vec<Opened>, Halt> {
    let found = living.instance(engine)?.engine.voice(VoiceId(this)).ok_or(Halt::Broken(Broken::State("XAudio2 の声が無い")))?;
    Ok(found.rack().opened())
}

/// 声 `this` の列を `listed` に入れ替え始める。作る声は `after` が持つ。
pub(super) fn start(living: &mut Living<'_>, (engine, this): (u32, u32), (leaving, old): (Leaving, Vec<Opened>), listed: Option<Listed>, after: After) -> Stepped {
    let audio = &living.instance(engine)?.engine;
    let found = match &after {
        After::Create { voice, .. } => voice,
        After::Set | After::Destroy | After::Release => audio.voice(VoiceId(this)).ok_or(Halt::Broken(Broken::State("XAudio2 の声が無い")))?,
    };
    let channels = found.channels();
    let rate = if listed.is_some() { effect_rate(audio, found) } else { 0 };
    let frames = frames_at(audio, rate);
    let (effects, enabled) = match listed {
        Some(Listed { effects, enabled }) => (effects, enabled),
        None => (Vec::new(), Vec::new()),
    };
    let build = Build { engine, voice: this, change: Change::new(leaving, effects, old), enabled, scratch: Block(0), channels, rate, frames, after };
    Ok(Step::Ask(Want::Scratch(SCRATCH), Next::Scratch(Box::new(build))))
}

/// エンジンの全ての声の効果の列を外してから、片付けを続ける。
pub(super) fn dissolve(living: &mut Living<'_>, engine: u32) -> Stepped {
    let now = living.now;
    let audio = &mut living.instance(engine)?.engine;
    let Departing { resets, unlocks } = audio.leaving();
    // 外し始めた後は拍を行わず、声は効果を持たない。
    audio.stop(now);
    audio.unseat();
    let change = Change::dissolving(&resets, unlocks);
    let build = Build { engine, voice: engine, change, enabled: Vec::new(), scratch: Block(0), channels: Channels::STEREO, rate: 0, frames: 0, after: After::Release };
    Ok(Step::Ask(Want::Scratch(SCRATCH), Next::Scratch(Box::new(build))))
}

/// 作業場を取った。
pub(super) fn prepared(living: &mut Living<'_>, mut build: Box<Build>, block: Option<u32>) -> Stepped {
    build.scratch = Block(block.ok_or(Halt::Broken(Broken::State("XAudio2 の作業場を取れない")))?);
    advance(living, build)
}

/// 次の呼び出しへ進む。終われば、終えた後のことを行う。
pub(super) fn advance(living: &mut Living<'_>, mut build: Box<Build>) -> Stepped {
    let call = match build.change.step() {
        Order::Done(done) => return finish(living, *build, done),
        Order::Call(call) => call,
    };
    // 前の列を外し始める前に、行っている拍を終え、声から列を外す。
    if matches!(call, Call::Unlock { .. } | Call::Reset { .. }) {
        if let Some(wait) = rest(&mut living.controlling(), build.engine)? {
            return Ok(Step::Ask(Want::Rest(wait), Next::Advance(build)));
        }
        let voice = VoiceId(build.voice);
        living.instance(build.engine)?.engine.seat(voice, Rack::default());
    }
    let invoke = prepare(living.guest.reborrow(), &build, call)?;
    let target = method(&mut living.guest, invoke.object, invoke.slot)?;
    let args = core::iter::once(invoke.object).chain(invoke.args).map(Argument::Value).collect();
    Ok(Step::Ask(Want::Invoke(Invoke { target, args }), Next::Called(build)))
}

/// 呼び出しが `result` を返した。
pub(super) fn returned(living: &mut Living<'_>, mut build: Box<Build>, result: u32) -> Stepped {
    let Order::Call(call) = build.change.step() else { return Err(Halt::Broken(Broken::State("XAudio2 の効果の呼び出しが無い"))) };
    let (answer, block) = answered(living.guest.reborrow(), &build, call, result)?;
    build.change.answer(answer).map_err(|_| Halt::Refused(LifeCase::EffectAnswer.into()))?;
    match block {
        Some(block) => Ok(Step::Ask(Want::Deeds(vec![Deed::Properties(block)]), Next::Advance(build))),
        None => advance(living, build),
    }
}

/// 呼び終えた列を声に置き、終えた後のことを行う。
fn finish(living: &mut Living<'_>, build: Build, done: Done) -> Stepped {
    let Build { engine, voice, enabled, after, scratch, .. } = build;
    let mut deeds = vec![Deed::Return(scratch.0)];
    let rack = rack_after(&done, enabled);
    match (after, done) {
        (After::Create { out, voice: made }, Done::Built(_)) => voices::keep(living, (engine, voice), Va::new(out), *made, rack, deeds),
        (After::Create { .. }, refused) => {
            deeds.push(Deed::Free(voice));
            end(deeds, match refused {
                Done::Failed(status) => status,
                Done::Built(_) | Done::Refused => REFUSED,
            })
        }
        (After::Set, done) => {
            if let Some(rack) = rack {
                living.instance(engine)?.engine.seat(VoiceId(voice), rack);
                deeds.extend(engine::poke(living, engine)?);
            }
            end(deeds, match done {
                Done::Built(_) => S_OK,
                Done::Refused => REFUSED,
                Done::Failed(status) => status,
            })
        }
        (After::Destroy, _) => Ok(Step::Ask(Want::Deeds(deeds), Next::Destroy { engine, voice })),
        (After::Release, _) => Ok(Step::Ask(Want::Deeds(deeds), Next::Release { engine })),
    }
}

