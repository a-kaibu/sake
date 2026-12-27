//! 鳴らすスレッド: 拍の時刻まで待ち、一回の拍を、知らせるたびにゲストの手続きを挟みながら進める。

use sake_num::{Absent, OrAbsent as _};
use kome::{Deadline, Duration, ExitCode, Interruptible, SignalOp, ThreadId, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::{Va, host_len};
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
use super::state::{Resting, Service, Xaudio2, time};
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
    let now = ctx.now();
    let at = time(ctx);
    let deadline = match ctx.dll_mut().instance_mut(engine)?.engine.idle(at) {
        Idle::Ready => return Ok(None),
        Idle::Until(due) => now.checked_add(Duration::from_nanos(due.0.saturating_sub(now.nanos()))).map(Deadline::At).absent(Absent::OutOfRange, Deadline::Never),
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
    let target = match ctx.read_or_raise::<u32>(Va::new(table).wrapping_add(notice.slot().wrapping_mul(4)))? {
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
        let case = match fault {
            sake_xaudio2_core::mix::Fault::DefaultMatrix => Xaudio2Case::DefaultMatrix,
            sake_xaudio2_core::mix::Fault::FilteredSound => Xaudio2Case::FilteredSound,
            sake_xaudio2_core::mix::Fault::ConvertedEffect => Xaudio2Case::ConvertedEffect,
        };
        unsupported("IXAudio2SourceVoice::Start", case)
    })?;
    match next {
        Step::Tell(tell) => call(ctx, tell, Then::Service).map(Some),
        Step::Read { voice, at, bytes } => read(ctx, engine, voice, Va::new(at.0), bytes),
        Step::Effect(job) => super::chain::process(ctx, engine, job).map(Some),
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

/// 眠っている鳴らすスレッドを、することができていれば起こす。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<(), End>)]
pub(super) fn poke(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<(), End> {
    let now = time(ctx);
    let found = ctx.dll_mut().instance_mut(engine)?;
    if !found.engine.poke(now) {
        return Ok(());
    }
    let thread = found.service.ok_or(state("眠るスレッドが無い"))?;
    let wake = ctx.dll().services.get(&thread).ok_or(state("眠るスレッドの控えが無い"))?.wake;
    ctx.raise_signal(wake)
}

/// 行っている拍が終わっていれば `false`。途中なら、終わるまで待つスレッドとして `then` を覚えて、待つ答えを返す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, Resting) -> Result<Option<Reply>, End>)]
pub(super) fn wait_rest(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, then: Resting) -> Result<Option<Reply>, End> {
    let found = ctx.dll().instance(engine)?;
    if !found.engine.passing() {
        return Ok(None);
    }
    let (first, thread) = (!found.awaited, found.service.ok_or(state("拍を行うスレッドが無い"))?);
    let rested = ctx.dll().services.get(&thread).ok_or(state("拍を行うスレッドの控えが無い"))?.rested;
    let (current, process) = (ctx.thread(), ctx.process());
    if first {
        ctx.env().kernel.signal(process, rested, SignalOp::Set(0))?;
        ctx.dll_mut().instance_mut(engine)?.awaited = true;
    }
    match or_limit(ctx.env().kernel.wait(current, &[rested], WaitMode::Any, Deadline::Never, Interruptible::No))?.map_err(End::Limit)? {
        WaitStart::Blocked => {
            ctx.dll_mut().resting.insert(current, then);
            Ok(Some(Reply::Block(Pending::Leaf(sake::win::api::Dll::Xaudio2_9))))
        }
        WaitStart::Done(_) => Err(state("下ろした拍の終わりの印が立っていた")),
    }
}

/// 拍の終わりを待っていたスレッドが起きた。
pub(super) fn woken(ctx: &mut Ctx<'_, '_, Xaudio2>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let then = ctx.dll_mut().resting.remove(&thread).ok_or(state("覚えていない拍の終わりの待ち"))?;
    match then {
        Resting::Release { engine } => super::engine::drop_engine(ctx, engine),
        Resting::Unregister { engine, listener } => super::engine::remove_listener(ctx, engine, listener),
        Resting::Stop { engine } => super::engine::halt(ctx, engine),
        Resting::Destroy { engine, voice } => super::voice::destroy(ctx, engine, voice),
        Resting::Chain { engine: _ } => {
            let build = ctx.dll_mut().building.remove(&thread).ok_or(state("覚えていない効果の列"))?;
            super::chain::advance(ctx, build)
        }
    }
}
