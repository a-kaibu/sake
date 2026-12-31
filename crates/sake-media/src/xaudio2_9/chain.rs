//! 声の効果の列 (XAPO) を作る、外す、効果に音を通す時の、ゲストの呼び出し。呼ぶ順は `sake_xaudio2_core::effects` が決める。

mod listing;
pub(super) use self::listing::listed;
mod processing;
pub use self::processing::{Processing};
pub(super) use self::processing::{process, passed_parameters, processed};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf::call_method;
use sake::win::step::{Guest, halted};
use sake::win::state;
use sake::win::args::ComObject;
use sake_xaudio2_core::building::{SCRATCH, answered, effect_rate, frames_at, prepare, rack_after};
pub(super) use sake_xaudio2_core::building::{After, Build, Listed};
use sake_xaudio2_core::effects::{Call, Change, Done, Leaving, Opened, Step};
use sake_xaudio2_core::units::Channels;
use sake_xaudio2_core::xapo::Block;
use sake_xaudio2_core::rack::Rack;
use sake_xaudio2_core::engine::Departing;
use sake_xaudio2_core::voice::{Kind, Voice, VoiceId};

use super::cases::Xaudio2Case;
use super::state::{Resting, Xaudio2, time};
use super::{Next, REFUSED, S_OK, making, service};

/// 効果の呼び出しを止めた時の、扱わない使い方の名前。
const API: &str = "IXAudio2Voice の効果";

/// 声 `this` の列を `listed` に入れ替え始める。`voice` は入れ替える声 (作る声なら作るもの)。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (u32, u32), (Leaving, Vec<Opened>), Option<Listed>, After) -> Result<Reply, End>)]
pub(super) fn start(ctx: &mut Ctx<'_, '_, Xaudio2>, (engine, this): (u32, u32), (leaving, old): (Leaving, Vec<Opened>), listed: Option<Listed>, after: After) -> Result<Reply, End> {
    let audio = &ctx.dll().instance(engine)?.engine;
    let found: &Voice = match &after {
        After::Create { voice, .. } => voice,
        After::Set | After::Destroy | After::Release => audio.voice(VoiceId(this)).ok_or(state("XAudio2 の声が無い"))?,
    };
    let channels = found.channels();
    let rate = if listed.is_some() { effect_rate(audio, found) } else { 0 };
    let frames = frames_at(audio, rate);
    let (effects, enabled) = match listed {
        Some(Listed { effects, enabled }) => (effects, enabled),
        None => (Vec::new(), Vec::new()),
    };
    let scratch = Block(ctx.heap_alloc_zeroed(SCRATCH)?.ok_or(state("XAudio2 の作業場を取れない"))?);
    let build = Build { engine, voice: this, change: Change::new(leaving, effects, old), enabled, scratch, channels, rate, frames, after };
    advance(ctx, build)
}

/// 次の呼び出しへ進む。終われば、終えた後のことを行う。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Build) -> Result<Reply, End>)]
pub(super) fn advance(ctx: &mut Ctx<'_, '_, Xaudio2>, mut build: Build) -> Result<Reply, End> {
    match build.change.step() {
        Step::Done(done) => finish(ctx, build, done),
        Step::Call(call) => {
            // 前の列を外し始める前に、行っている拍を終え、声から列を外す。
            if matches!(call, Call::Unlock { .. } | Call::Reset { .. }) {
                if ctx.dll().instance(build.engine)?.engine.passing() {
                    let engine = build.engine;
                    let thread = ctx.thread();
                    ctx.dll_mut().building.insert(thread, build);
                    return service::wait_rest(ctx, engine, Resting::Chain { engine })?.ok_or(state("XAudio2 の拍が行われていない"));
                }
                let voice = VoiceId(build.voice);
                ctx.dll_mut().instance_mut(build.engine)?.engine.seat(voice, Rack::default());
            }
            perform(ctx, build, call)
        }
    }
}

/// 呼び出し `call` を行う。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Build, Call) -> Result<Reply, End>)]
fn perform(ctx: &mut Ctx<'_, '_, Xaudio2>, build: Build, call: Call) -> Result<Reply, End> {
    let (process, at) = (ctx.process(), ctx.at());
    let (_, _, env) = ctx.parts();
    let invoke = match prepare(Guest::new(env, process), &build, call) {
        Ok(invoke) => invoke,
        Err(halt) => return halted(API, at, halt),
    };
    let args = invoke.args.into_iter().map(Arg::Value).collect();
    call_method(ctx, ComObject(invoke.object), invoke.slot, args, &Next::Chain { build: Box::new(build) })
}

/// 呼び出しが `result` を返した。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Build, u32) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Xaudio2>, mut build: Build, result: u32) -> Result<Reply, End> {
    let Step::Call(call) = build.change.step() else { return Err(state("XAudio2 の効果の呼び出しが無い")) };
    let (process, at) = (ctx.process(), ctx.at());
    let (_, _, env) = ctx.parts();
    let (answer, block) = match answered(Guest::new(env, process), &build, call, result) {
        Ok(answered) => answered,
        Err(halt) => return halted(API, at, halt),
    };
    if let Some(block) = block && !ctx.heap_free(block) {
        return Err(unsupported("IXAPO::GetRegistrationProperties", Xaudio2Case::PropertiesBlock));
    }
    build.change.answer(answer).map_err(|_| unsupported("IXAudio2Voice の効果", Xaudio2Case::EffectAnswer))?;
    advance(ctx, build)
}

/// 呼び終えた列を声に置き、終えた後のことを行う。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Build, Done) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, Xaudio2>, build: Build, done: Done) -> Result<Reply, End> {
    ctx.heap_return(build.scratch.0, "XAudio2 の作業場")?;
    let Build { engine, voice, enabled, after, .. } = build;
    let rack = rack_after(&done, enabled);
    match (after, done) {
        (After::Create { out, voice: made }, Done::Built(_)) => {
            let now = time(ctx);
            if let Err(reply) = ctx.write_or_raise(Va::new(out), &voice.to_le_bytes())? {
                return Ok(reply);
            }
            ctx.dll_mut().voices.insert(voice, engine);
            let main = matches!(made.kind(), Kind::Master);
            let audio = &mut ctx.dll_mut().instance_mut(engine)?.engine;
            audio.add(VoiceId(voice), *made, now);
            if let Some(rack) = rack {
                audio.seat(VoiceId(voice), rack);
            }
            if main {
                making::mastered(ctx, engine)?;
            } else {
                service::poke(ctx, engine)?;
            }
            Ok(Reply::Return(S_OK))
        }
        (After::Create { .. }, refused) => {
            ctx.free_com_object(voice)?;
            Ok(Reply::Return(match refused {
                Done::Failed(status) => status,
                Done::Built(_) | Done::Refused => REFUSED,
            }))
        }
        (After::Set, done) => {
            if let Some(rack) = rack {
                ctx.dll_mut().instance_mut(engine)?.engine.seat(VoiceId(voice), rack);
                service::poke(ctx, engine)?;
            }
            Ok(Reply::Return(match done {
                Done::Built(_) => S_OK,
                Done::Refused => REFUSED,
                Done::Failed(status) => status,
            }))
        }
        (After::Destroy, _) => super::voice::destroy(ctx, engine, voice),
        (After::Release, _) => super::engine::drop_engine(ctx, engine),
    }
}

/// エンジンの全ての声の効果の列を外してから、片付けを続ける。`this` はエンジンの番地。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<Reply, End>)]
pub(super) fn dissolve(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<Reply, End> {
    let now = time(ctx);
    let audio = &mut ctx.dll_mut().instance_mut(engine)?.engine;
    let Departing { resets, unlocks } = audio.leaving();
    // 外し始めた後は拍を行わず、声は効果を持たない。
    audio.stop(now);
    audio.unseat();
    let scratch = Block(ctx.heap_alloc_zeroed(SCRATCH)?.ok_or(state("XAudio2 の作業場を取れない"))?);
    let change = Change::dissolving(&resets, unlocks);
    let build = Build { engine, voice: engine, change, enabled: Vec::new(), scratch, channels: Channels::STEREO, rate: 0, frames: 0, after: After::Release };
    advance(ctx, build)
}

/// 声の効果の列の持つ参照。
pub(super) fn opened(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32, this: u32) -> Result<Vec<Opened>, End> {
    let found = ctx.dll().instance(engine)?.engine.voice(VoiceId(this)).ok_or(state("XAudio2 の声が無い"))?;
    Ok(found.rack().opened())
}
