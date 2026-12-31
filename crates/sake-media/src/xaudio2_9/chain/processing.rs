//! 一回の処理で、声の効果の Process を順に呼ぶ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf::call_method;
use sake::win::state;
use sake::win::step::{Guest, halted};
use sake::win::args::ComObject;
use sake_save::Save;
use sake_xaudio2_core::piece::{self, size_of, write};
use sake_xaudio2_core::xapo::Block;
use sake_xaudio2_core::rack::Job;
use super::super::cases::Xaudio2Case;
use super::super::state::Xaudio2;
use super::super::{Next, service};

/// 一拍を通す時の、扱わない使い方の名前。
const API: &str = "IXAPO::Process";

/// 音を通す途中。
#[derive(Debug, Save)]
pub struct Processing {
    /// エンジン。
    pub(crate) engine: u32,
    /// 頼み。
    pub(super) job: Job,
    /// 作業場。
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
    let block = Block(ctx.heap_alloc(size_of(&job))?.ok_or(state("XAudio2 の一拍の場所を取れない"))?);
    let frames = frames_of(ctx, engine, &job)?;
    let (process, at) = (ctx.process(), ctx.at());
    let (_, _, env) = ctx.parts();
    let args = match write(Guest::new(env, process), block, &job, frames) {
        Ok(args) => args,
        Err(halt) => return halted(API, at, halt),
    };
    let args = args.into_iter().map(Arg::Value).collect();
    let effect = job.effect;
    let next = Next::Processed { processing: Box::new(Processing { engine, job, block }) };
    call_method(ctx, ComObject(effect.0.get()), 10, args, &next)
}

/// 頼みの標本の数 (チャンネルごと)。
fn frames_of(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32, job: &Job) -> Result<u32, End> {
    piece::frames_of(&ctx.dll().instance(engine)?.engine, job).ok_or(state("XAudio2 の声が無い"))
}

/// SetParameters が戻った: 音を通す。
pub(crate) fn passed_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, Processing { engine, job, block }: Processing) -> Result<Reply, End> {
    ctx.heap_return(block.0, "XAudio2 のパラメータ")?;
    process(ctx, engine, job)
}

/// Process が戻った: 出力を読んで、拍を続ける。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Processing) -> Result<Reply, End>)]
pub(crate) fn processed(ctx: &mut Ctx<'_, '_, Xaudio2>, Processing { engine, job, block }: Processing) -> Result<Reply, End> {
    let (process, at) = (ctx.process(), ctx.at());
    let (_, _, env) = ctx.parts();
    let (frames, silent, samples) = match piece::read(Guest::new(env, process), block, job.samples.len()) {
        Ok(read) => read,
        Err(halt) => return halted("IXAPO::Process", at, halt),
    };
    if frames != frames_of(ctx, engine, &job)? {
        return Err(unsupported("IXAPO::Process", Xaudio2Case::EffectFrames));
    }
    ctx.heap_return(block.0, "XAudio2 の一拍")?;
    ctx.dll_mut().instance_mut(engine)?.engine.processed(samples, silent);
    let thread = ctx.thread();
    service::run(ctx, thread)
}
