//! 一回の処理で、声の効果の Process を順に呼ぶ。

use sake::end::End;
use sake::guest::{Va, host_len, le_bytes};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf::call_method;
use sake::win::state;
use sake::win::args::ComObject;
use sake_save::Save;
use sake_xaudio2_core::xapo::{Block, bytes_for, bytes_of, frames_in, samples_of};
use sake_xaudio2_core::rack::Job;
use super::super::cases::Xaudio2Case;
use super::super::state::Xaudio2;
use super::super::{Next, service};

/// 効果に音を通す時の作業場の中の、入力の XAPO_PROCESS_BUFFER_PARAMETERS、出力のもの、標本。
pub(super) const PIECE_IN: u32 = 0;

/// 出力の XAPO_PROCESS_BUFFER_PARAMETERS。
pub(super) const PIECE_OUT: u32 = 12;

/// 標本の始まり。
pub(super) const SAMPLES_AT: u32 = 24;

/// 音を通す途中。
#[derive(Debug, Save)]
pub struct Processing {
    /// エンジン。
    #[save(1)]
    pub(crate) engine: u32,
    /// 頼み。
    #[save(2)]
    pub(super) job: Job,
    /// 作業場。
    #[save(3)]
    pub(super) block: Block,
}

/// 頼み `job` を行う: パラメータがあれば渡してから、音を通す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, Job) -> Result<Reply, End>)]
pub(crate) fn process(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, mut job: Job) -> Result<Reply, End> {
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
pub(super) fn frames_of(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32, job: &Job) -> Result<u32, End> {
    let found = ctx.dll().instance(engine)?.engine.voice(job.voice).ok_or(state("XAudio2 の声が無い"))?;
    Ok(frames_in(job.samples.len(), found.channels()))
}

/// SetParameters が戻った: 音を通す。
pub(crate) fn passed_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, Processing { engine, job, block }: Processing) -> Result<Reply, End> {
    ctx.heap_return(block.0, "XAudio2 のパラメータ")?;
    process(ctx, engine, job)
}

/// Process が戻った: 出力を読んで、拍を続ける。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Processing) -> Result<Reply, End>)]
pub(crate) fn processed(ctx: &mut Ctx<'_, '_, Xaudio2>, Processing { engine, job, block }: Processing) -> Result<Reply, End> {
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
