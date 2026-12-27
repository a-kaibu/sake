//! 声の効果の列 (XAPO) を作る、外す、効果に音を通す時の、ゲストの呼び出し。呼ぶ順は `sake_xaudio2_core::effects` が決める。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::{Va, host_len, le_bytes};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf::call_method;
use sake::win::ole32::com::guid;
use sake::win::state;
use sake::win::args::ComObject;
use sake_save::Save;
use sake_xaudio2_core::effects::{Answer, Call, Change, Done, Face, Leaving, Object, Opened, Step};
use sake_xaudio2_core::units::{Channels, Rate};
use sake_xaudio2_core::xapo::{Block, bytes_for, bytes_of, descriptor_bytes, descriptors, float_format, frames_in, samples_of, succeeded};
use sake_xaudio2_core::rack::{Job, Rack};
use sake_xaudio2_core::engine::Departing;
use sake_xaudio2_core::voice::{Kind, Voice, VoiceId};
use std::num::NonZeroU32;

use super::cases::Xaudio2Case;
use super::state::{Resting, Xaudio2, time};
use super::{Next, REFUSED, S_OK, making, service};

/// 列の長さの上限。測った範囲より長い列は扱わない。
const LONGEST: u32 = 32;

/// 効果を呼ぶための作業場の大きさ。
const SCRATCH: u32 = 80;
/// 作業場の中の、問い合わせる IID。
const IID_AT: u32 = 0;
/// 作業場の中の、出力先の番地。
const OUT_AT: u32 = 16;
/// 作業場の中の WAVEFORMATEXTENSIBLE。
const FORMAT_AT: u32 = 20;
/// 作業場の中の、入力の XAPO_LOCKFORPROCESS_BUFFER_PARAMETERS。
const LOCK_IN_AT: u32 = 60;
/// 作業場の中の、出力の XAPO_LOCKFORPROCESS_BUFFER_PARAMETERS。
const LOCK_OUT_AT: u32 = 68;

/// 列を作り終えた後で行うこと。
#[derive(Debug, Save)]
pub(super) enum After {
    /// 作る声を足し、出力先に書く。
    #[save(1)]
    Create {
        /// 出力先。
        #[save(1)]
        out: u32,
        /// 作る声。
        #[save(2)]
        voice: Box<Voice>,
    },
    /// SetEffectChain。
    #[save(2)]
    Set,
    /// DestroyVoice。
    #[save(3)]
    Destroy,
    /// エンジンの最後の Release。
    #[save(4)]
    Release,
}

/// 作っている途中の効果の列。
#[derive(Debug, Save)]
pub struct Build {
    /// エンジン。
    #[save(1)]
    pub(super) engine: u32,
    /// 声の番地。作る声なら、作る区画の番地。
    #[save(2)]
    voice: u32,
    /// 呼ぶ順。
    #[save(3)]
    change: Change,
    /// 新しい列の、初めに掛けるか。
    #[save(4)]
    enabled: Vec<bool>,
    /// 呼び出しに渡す作業場。
    #[save(5)]
    scratch: Block,
    /// 声のチャンネルの数。
    #[save(6)]
    channels: Channels,
    /// 効果の扱う周波数。
    #[save(7)]
    rate: u32,
    /// 一拍の標本の数。
    #[save(8)]
    frames: u32,
    /// 終えた後。
    #[save(9)]
    after: After,
}

/// ゲストから読んだ、効果の列の記述。
pub(super) struct Listed {
    /// 効果の番地 (NULL は `None`)。
    effects: Vec<Option<Object>>,
    /// 初めに掛けるか。
    enabled: Vec<bool>,
}

/// `chain` の XAUDIO2_EFFECT_CHAIN を読む。空の列は `None`。出力のチャンネルの数は `channels` でなければならない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, &str, Va, u16) -> Result<Result<Option<Listed>, Reply>, End>)]
pub(super) fn listed(ctx: &mut Ctx<'_, '_, Xaudio2>, api: &'static str, chain: Va, channels: u16) -> Result<Result<Option<Listed>, Reply>, End> {
    let [count, first] = match ctx.read_or_raise::<[u32; 2]>(chain)? {
        Ok(words) => words,
        Err(reply) => return Ok(Err(reply)),
    };
    if count == 0 {
        return Ok(Ok(None));
    }
    if count > LONGEST {
        return Err(unsupported(api, Xaudio2Case::EffectChain));
    }
    let process = ctx.process();
    let read = sake::win::abi::read_vec(process, ctx.env(), Va::new(first), host_len(descriptor_bytes(count)));
    let at = ctx.at();
    let bytes = match sake::win::abi::Guest::or_raise(read, at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let mut listed = Listed { effects: Vec::new(), enabled: Vec::new() };
    for [effect, enabled, outputs] in descriptors(&bytes) {
        if outputs != u32::from(channels) {
            // 音量メーターはチャンネルの数を変えられず、Windows は列を断る (guest/xaudiometer.golden の source.mono)。
            if ctx.dll().meters.contains_key(&effect) {
                return Ok(Err(Reply::Return(super::REFUSED)));
            }
            return Err(unsupported(api, Xaudio2Case::EffectChannels));
        }
        listed.effects.push(NonZeroU32::new(effect).map(Object));
        listed.enabled.push(enabled != 0);
    }
    Ok(Ok(Some(listed)))
}

/// 声の効果の扱う周波数: 混ぜる声と主の声は自分の周波数、ソース声は出力先の周波数 (周波数の変換の後の標本を扱う。
/// guest/xaudiofx.golden の converted)。送り先の無いソース声は自分の周波数。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, &Voice) -> Result<u32, End>)]
pub(super) fn effect_rate(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32, voice: &Voice) -> Result<u32, End> {
    let audio = &ctx.dll().instance(engine)?.engine;
    let rate = match voice.kind() {
        Kind::Source(source) => {
            let target = voice.sends().first().and_then(|send| audio.voice(send.to())).map(Voice::rate);
            target.absent(Absent::Omitted, source.format().rate())
        }
        Kind::Submix { .. } | Kind::Master => voice.rate(),
    };
    Ok(rate.hertz())
}

/// 声 `this` の列を `listed` に入れ替え始める。`voice` は入れ替える声 (作る声なら作るもの)。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (u32, u32), (Leaving, Vec<Opened>), Option<Listed>, After) -> Result<Reply, End>)]
pub(super) fn start(ctx: &mut Ctx<'_, '_, Xaudio2>, (engine, this): (u32, u32), (leaving, old): (Leaving, Vec<Opened>), listed: Option<Listed>, after: After) -> Result<Reply, End> {
    let (channels, rate) = {
        let found: &Voice = match &after {
            After::Create { voice, .. } => voice,
            After::Set | After::Destroy | After::Release => ctx.dll().instance(engine)?.engine.voice(VoiceId(this)).ok_or(state("XAudio2 の声が無い"))?,
        };
        let channels = found.channels();
        let rate = match listed {
            Some(_) => effect_rate(ctx, engine, found)?,
            None => 0,
        };
        (channels, rate)
    };
    let frames = match Rate::new(rate) {
        Some(rate) => ctx.dll().instance(engine)?.engine.quantum().frames(rate).0,
        None => 0,
    };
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
    let scratch = build.scratch;
    let (object, slot, args) = match call {
        Call::Query { on, face } => {
            let iid = match face {
                Face::Effect => guid(0xa410_b984, 0x9839, 0x4819, [0xa0, 0xbe, 0x28, 0x56, 0xae, 0x6b, 0x3a, 0xdb]),
                Face::Parameters => guid(0x26d9_5c66, 0x80f2, 0x499a, [0xad, 0x54, 0x5a, 0xe7, 0xf0, 0x1c, 0x6d, 0x98]),
            };
            if let Err(reply) = ctx.write_or_raise(Va::new(scratch.at(IID_AT)), &iid)? {
                return Ok(reply);
            }
            if let Err(reply) = ctx.write_or_raise(Va::new(scratch.at(OUT_AT)), &0u32.to_le_bytes())? {
                return Ok(reply);
            }
            (on, 0, vec![Arg::Value(scratch.at(IID_AT)), Arg::Value(scratch.at(OUT_AT))])
        }
        Call::Properties { on } => {
            if let Err(reply) = ctx.write_or_raise(Va::new(scratch.at(OUT_AT)), &0u32.to_le_bytes())? {
                return Ok(reply);
            }
            (on, 3, vec![Arg::Value(scratch.at(OUT_AT))])
        }
        Call::Release { on } => (on, 2, Vec::new()),
        Call::Lock { on, .. } => {
            let format = float_format(build.channels, build.rate);
            let locks = le_bytes(&[scratch.at(FORMAT_AT), build.frames]);
            for (at, bytes) in [(FORMAT_AT, format.as_slice()), (LOCK_IN_AT, locks.as_slice()), (LOCK_OUT_AT, locks.as_slice())] {
                if let Err(reply) = ctx.write_or_raise(Va::new(scratch.at(at)), bytes)? {
                    return Ok(reply);
                }
            }
            (on, 8, vec![Arg::Value(1), Arg::Value(scratch.at(LOCK_IN_AT)), Arg::Value(1), Arg::Value(scratch.at(LOCK_OUT_AT))])
        }
        Call::Unlock { on } => (on, 9, Vec::new()),
        Call::Reset { on } => (on, 7, Vec::new()),
    };
    call_method(ctx, ComObject(object.0.get()), slot, args, &Next::Chain { build: Box::new(build) })
}

/// 呼び出しが `result` を返した。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Build, u32) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Xaudio2>, mut build: Build, result: u32) -> Result<Reply, End> {
    let Step::Call(call) = build.change.step() else { return Err(state("XAudio2 の効果の呼び出しが無い")) };
    let answer = match call {
        Call::Query { .. } => {
            let found = match ctx.read_or_raise::<u32>(Va::new(build.scratch.at(OUT_AT)))? {
                Ok(found) => found,
                Err(reply) => return Ok(reply),
            };
            match NonZeroU32::new(found) {
                Some(found) if succeeded(result) => Answer::Found(Object(found)),
                Some(_) | None => Answer::Missing,
            }
        }
        Call::Properties { .. } => {
            let block = match ctx.read_or_raise::<u32>(Va::new(build.scratch.at(OUT_AT)))? {
                Ok(block) => block,
                Err(reply) => return Ok(reply),
            };
            if succeeded(result) && block != 0 && !ctx.heap_free(block) {
                return Err(unsupported("IXAPO::GetRegistrationProperties", Xaudio2Case::PropertiesBlock));
            }
            Answer::Status(result)
        }
        Call::Release { .. } | Call::Lock { .. } | Call::Unlock { .. } | Call::Reset { .. } => Answer::Status(result),
    };
    build.change.answer(answer).map_err(|_| unsupported("IXAudio2Voice の効果", Xaudio2Case::EffectAnswer))?;
    advance(ctx, build)
}

/// 呼び終えた列を声に置き、終えた後のことを行う。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Build, Done) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, Xaudio2>, build: Build, done: Done) -> Result<Reply, End> {
    ctx.heap_return(build.scratch.0, "XAudio2 の作業場")?;
    let Build { engine, voice, enabled, after, .. } = build;
    let rack = match &done {
        Done::Built(opened) => Some(Rack::new(opened.iter().copied().zip(enabled))),
        Done::Refused => None,
        Done::Failed(_) => Some(Rack::default()),
    };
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

/// 効果に音を通す時の作業場の中の、入力の XAPO_PROCESS_BUFFER_PARAMETERS、出力のもの、標本。
const PIECE_IN: u32 = 0;
/// 出力の XAPO_PROCESS_BUFFER_PARAMETERS。
const PIECE_OUT: u32 = 12;
/// 標本の始まり。
const SAMPLES_AT: u32 = 24;

/// 音を通す途中。
#[derive(Debug, Save)]
pub struct Processing {
    /// エンジン。
    #[save(1)]
    pub(super) engine: u32,
    /// 頼み。
    #[save(2)]
    job: Job,
    /// 作業場。
    #[save(3)]
    block: Block,
}

/// 頼み `job` を行う: パラメータがあれば渡してから、音を通す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, Job) -> Result<Reply, End>)]
pub(super) fn process(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, mut job: Job) -> Result<Reply, End> {
    if let Some((parameters, bytes)) = job.parameters.take() {
        let size = u32::try_from(bytes.len()).map_err(|_| state("XAudio2 のパラメータが大きすぎる"))?;
        let block = Block(ctx.heap_alloc(size)?.ok_or(state("XAudio2 のパラメータの場所を取れない"))?);
        if let Err(reply) = ctx.write_or_raise(Va::new(block.0), &bytes)? {
            return Ok(reply);
        }
        let next = Next::Parameters { processing: Box::new(Processing { engine, job, block }) };
        return call_method(ctx, ComObject(parameters.0.get()), 3, vec![Arg::Value(block.0), Arg::Value(size)], &next);
    }
    let bytes = bytes_of(&job.samples);
    let block = ctx.heap_alloc(Block(bytes_for(job.samples.len())).at(SAMPLES_AT))?.ok_or(state("XAudio2 の一拍の場所を取れない"))?;
    let block = Block(block);
    let frames = frames_of(ctx, engine, &job)?;
    let flags = u32::from(!job.silent);
    let data = block.at(SAMPLES_AT);
    for (at, words) in [(PIECE_IN, [data, flags, frames]), (PIECE_OUT, [data, flags, frames])] {
        if let Err(reply) = ctx.write_or_raise(Va::new(block.at(at)), &le_bytes(&words))? {
            return Ok(reply);
        }
    }
    if let Err(reply) = ctx.write_or_raise(Va::new(data), &bytes)? {
        return Ok(reply);
    }
    let args = vec![Arg::Value(1), Arg::Value(block.at(PIECE_IN)), Arg::Value(1), Arg::Value(block.at(PIECE_OUT)), Arg::Value(u32::from(job.enabled))];
    let effect = job.effect;
    let next = Next::Processed { processing: Box::new(Processing { engine, job, block }) };
    call_method(ctx, ComObject(effect.0.get()), 10, args, &next)
}

/// 頼みの標本の数 (チャンネルごと)。
fn frames_of(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32, job: &Job) -> Result<u32, End> {
    let found = ctx.dll().instance(engine)?.engine.voice(job.voice).ok_or(state("XAudio2 の声が無い"))?;
    Ok(frames_in(job.samples.len(), found.channels()))
}

/// SetParameters が戻った: 音を通す。
pub(super) fn passed_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, Processing { engine, job, block }: Processing) -> Result<Reply, End> {
    ctx.heap_return(block.0, "XAudio2 のパラメータ")?;
    process(ctx, engine, job)
}

/// Process が戻った: 出力を読んで、拍を続ける。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Processing) -> Result<Reply, End>)]
pub(super) fn processed(ctx: &mut Ctx<'_, '_, Xaudio2>, Processing { engine, job, block }: Processing) -> Result<Reply, End> {
    let [_, flags, frames] = match ctx.read_or_raise::<[u32; 3]>(Va::new(block.at(PIECE_OUT)))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if frames != frames_of(ctx, engine, &job)? {
        return Err(unsupported("IXAPO::Process", Xaudio2Case::EffectFrames));
    }
    let silent = flags == 0;
    let samples = if silent {
        vec![0.0; job.samples.len()]
    } else {
        let process = ctx.process();
        let read = sake::win::abi::read_vec(process, ctx.env(), Va::new(block.at(SAMPLES_AT)), host_len(bytes_for(job.samples.len())));
        let at = ctx.at();
        match sake::win::abi::Guest::or_raise(read, at)? {
            Ok(bytes) => samples_of(&bytes),
            Err(reply) => return Ok(reply),
        }
    };
    ctx.heap_return(block.0, "XAudio2 の一拍")?;
    ctx.dll_mut().instance_mut(engine)?.engine.processed(samples, silent);
    let thread = ctx.thread();
    service::run(ctx, thread)
}
