//! 鳴らすスレッド: 拍の時刻まで待ち、一回の拍を、知らせるたびにゲストの手続きを挟みながら進める。

use sake_xaudio2_core::queries::VoiceCase;
use kome::{Deadline, ExitCode, Instant, Interruptible, SignalOp, ThreadId, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::{Item, Va, host_len};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::leaf::{Loans, enter};
use sake::win::{Env, Pending, Reply, Windows, state};
use sake::win::api::At;
use sake_xaudio2_core::engine::Idle;
use sake_xaudio2_core::pass::{Step, Tell};
use sake_xaudio2_core::voice::VoiceId;

use super::cases::Xaudio2Case;
use super::output;
use super::state::{Xaudio2, time};
use sake_xaudio2_core::state::Service;
use sake::win::api::unsupported;

/// 鳴らすスレッドの一回分。XAudio2 の鳴らすスレッドでなければ `None`。
pub(super) fn serve(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId) -> Result<Option<Reply>, End> {
    let at = At { thread, eip: Windows::wave_service_gate() };
    let mut ctx: Ctx<'_, '_, Xaudio2> = enter(loans, (win, env), at)?;
    if !ctx.dll().services.contains_key(&thread) {
        return Ok(None);
    }
    run(&mut ctx, thread).map(Some)
}

/// 次の知らせか待ちまで進める。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, ThreadId) -> Result<Reply, End>)]
pub(super) fn run(ctx: &mut Ctx<'_, '_, Xaudio2>, thread: ThreadId) -> Result<Reply, End> {
    let service = *ctx.dll().services.get(&thread).ok_or(state("XAudio2 の鳴らすスレッドの控えが無い"))?;
    let Some(engine) = service.engine else {
        ctx.dll_mut().services.remove(&thread);
        let process = ctx.process();
        ctx.env().kernel.release_object(process, service.wake)?;
        ctx.env().kernel.release_object(process, service.rested)?;
        ctx.env().kernel.terminate_thread(thread, ExitCode::new(0))?;
        return Ok(Reply::Ended);
    };
    loop {
        let reply = if ctx.dll().instance(engine)?.engine.passing() { step(ctx, engine, service)? } else { rest(ctx, engine, service)? };
        if let Some(reply) = reply {
            return Ok(reply);
        }
    }
}

/// 拍の間: 次の拍の時刻か、することができるまで待つ。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, Service) -> Result<Option<Reply>, End>)]
fn rest(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, service: Service) -> Result<Option<Reply>, End> {
    let at = time(ctx);
    let deadline = match ctx.dll_mut().instance_mut(engine)?.engine.idle(at) {
        Idle::Ready => return Ok(None),
        Idle::Until(due) => Deadline::At(Instant::from_nanos(due.max(at).0)),
        Idle::Sleep => Deadline::Never,
    };
    let thread = ctx.thread();
    match or_limit(ctx.env().kernel.wait(thread, &[service.wake], WaitMode::Any, deadline, Interruptible::No))?.map_err(End::Limit)? {
        WaitStart::Blocked => Ok(Some(Reply::Block(Pending::Service))),
        WaitStart::Done(_) => Ok(None),
    }
}

/// 知らせの受け手の関数を呼ぶ答え。関数の表は呼ぶたびに読む。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Tell, Then) -> Result<Reply, End>)]
pub(super) fn call(ctx: &mut Ctx<'_, '_, Xaudio2>, Tell { listener, notice }: Tell, then: Then) -> Result<Reply, End> {
    let object = listener.0;
    let table = match ctx.read_or_raise::<u32>(Va::new(object))? {
        Ok(table) => table,
        Err(reply) => return Ok(reply),
    };
    let target = match ctx.read_or_raise::<u32>(Va::new(table).item(Item { index: notice.slot(), size: 4 }))? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let args = std::iter::once(object).chain(notice.value()).map(Arg::Value).collect();
    Ok(Reply::Call(Callback { target, args, then }))
}

/// 拍を一歩進める。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, Service) -> Result<Option<Reply>, End>)]
fn step(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, service: Service) -> Result<Option<Reply>, End> {
    let next = ctx.dll_mut().instance_mut(engine)?.engine.step().map_err(|fault| {
        let case: sake::win::cases::Case = match fault {
            sake_xaudio2_core::mix::Fault::DefaultMatrix => VoiceCase::DefaultMatrix.into(),
            sake_xaudio2_core::mix::Fault::FilteredSound => Xaudio2Case::FilteredSound.into(),
            sake_xaudio2_core::mix::Fault::ConvertedEffect => Xaudio2Case::ConvertedEffect.into(),
        };
        unsupported("IXAudio2SourceVoice::Start", case)
    })?;
    match next {
        Step::Tell(tell) => call(ctx, tell, Then::Service).map(Some),
        Step::Read { voice, at, bytes } => read(ctx, engine, voice, Va::new(at.0), bytes),
        Step::Effect(job) => super::processing::process(ctx, engine, job).map(Some),
        Step::Play(pieces) => {
            output::play(ctx, engine, pieces)?;
            Ok(None)
        }
        Step::Rest => {
            if std::mem::take(&mut ctx.dll_mut().instance_mut(engine)?.awaited) {
                let process = ctx.process();
                ctx.env().kernel.signal(process, service.rested, SignalOp::Set(1))?;
            }
            Ok(None)
        }
    }
}

/// 声 `voice` が使う標本の `bytes` バイトを `at` から読んで、状態に渡す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, VoiceId, Va, u32) -> Result<Option<Reply>, End>)]
fn read(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, voice: VoiceId, at: Va, bytes: u32) -> Result<Option<Reply>, End> {
    let count = host_len(bytes);
    let process = ctx.process();
    let read = sake::win::abi::read_vec(process, ctx.env(), at, count);
    let place = ctx.at();
    let bytes = match sake::win::abi::Guest::or_raise(read, place)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Some(reply)),
    };
    if ctx.dll_mut().instance_mut(engine)?.engine.took(voice, &bytes).is_err() {
        return Err(unsupported("IXAudio2SourceVoice の ADPCM の復号", Xaudio2Case::AdpcmPredictor));
    }
    Ok(None)
}
