//! 装置が起こすこと ([`Effect`]) を起こす殻と、装置を進めて通知する通知のスレッド。

use kome::{Deadline, SignalOp};
use sake::end::End;
use sake::host::{Output, Sound, SoundStream};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::handles::Object;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Reply, state};
use sake_save::Save;
use sake_winapi::invoke::Invoke;
use sake_winmm_core::wave::effects::{Asked, Effect, Notice, advance, deliver};

use super::super::needs::{self};
use super::super::{Notify, Winmm};
use super::*;

/// 並びの順に起こす。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Vec<Effect>) -> Result<(), End>)]
fn perform(ctx: &mut Ctx<'_, '_, Winmm>, effects: Vec<Effect>) -> Result<(), End> {
    for effect in effects {
        match effect {
            Effect::Play { stream, at, bytes } => ctx.parts().2.outputs.push(Output::Sound(Sound::Play { stream: SoundStream(stream), at, bytes })),
            Effect::Close { stream } => ctx.parts().2.outputs.push(Output::Sound(Sound::Close { stream: SoundStream(stream) })),
            Effect::Wake(wake) => {
                let (_, core, env) = ctx.parts();
                env.kernel.signal(core.process, wake, SignalOp::Set(1))?;
            }
            Effect::Event(event) => {
                let (_, core, env) = ctx.parts();
                if let Some(Object::Event(signal)) = core.handles.get(event)
                    && signal.rights.changes().is_ok()
                {
                    env.kernel.signal(core.process, signal.object, SignalOp::Set(1))?;
                }
            }
            Effect::Thread(number, Notice { message, handle, param }) => needs::post_to_thread(ctx, number, message, handle, param)?,
            Effect::Window(window, Notice { message, handle, param }) => needs::post_to_window(ctx, window, message, handle, param)?,
        }
    }
    Ok(())
}

impl Carry<Winmm> for Asked {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Asked::Effects(effects) => {
                perform(ctx, effects)?;
                Ok(Carried::Now((), keep))
            }
            Asked::Call(invoke) => Ok(match <Invoke as Carry<Winmm>>::carry(invoke, ctx, keep)? {
                Carried::Now(_, keep) => Carried::Now((), keep),
                Carried::Later(reply) => Carried::Later(reply),
            }),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        match arrived {
            Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Arrived::Returned(..) => Ok(()),
            Arrived::Woken(_) => Err(state("関数の戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}

/// 通知の手続きの引数 (`[HWAVEOUT, メッセージ, param1]` と番地の幅の dwInstance)。
fn callback_args([handle, message, param]: [u32; 3], instance: u64) -> Vec<Arg> {
    vec![Arg::Value(handle), Arg::Value(message), Arg::Exact(instance), Arg::Value(param), Arg::Value(0)]
}

/// 開いた・閉じたの通知 (呼んだスレッドで、関数から戻る前に届ける)。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
pub(super) fn announce(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32, message: u32) -> Result<Reply, End> {
    let notify = ctx.dll().waves.get(&handle).map(|wave| wave.notify).ok_or(state("装置が無い"))?;
    let notice = Notice { message, handle, param: 0 };
    match notify {
        Notify::Function { proc_addr, instance } => {
            let args = callback_args([handle, message, 0], instance);
            Ok(Reply::Call(Callback { target: proc_addr, args, then: Then::Value(MMSYSERR_NOERROR) }))
        }
        Notify::Nothing | Notify::Event(_) | Notify::Window(_) | Notify::Thread(_) => {
            perform(ctx, deliver(notify, notice).into_iter().collect())?;
            Ok(Reply::Return(MMSYSERR_NOERROR))
        }
    }
}

/// 装置を今まで進め、鳴らした音をホストへ渡し、返ったバッファに印を付けて通知する。
/// 手続きの通知は通知のスレッドの列へ積み、そのスレッドを起こす。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<(), End>)]
fn settle(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32) -> Result<(), End> {
    let process = ctx.process();
    let (winmm, _, env) = ctx.parts();
    let now = env.kernel.now();
    let wave = winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    let advanced = advance(wave, &mut sake::win::step::Guest::new(env, process), sake::win::args::Handle(handle), now);
    let (_, effects) = advanced.map_err(|halt| sake::win::step::ended("waveOutWrite", halt))?;
    perform(ctx, effects)
}

/// 通知のスレッドの一回分: 装置を進めて通知し、手続きの通知があれば呼び、無ければ次の知らせか
/// 次のバッファの返る時刻まで待つ。閉じた装置なら、スレッドを終える。文脈の位置は通知のスレッドの入口。
pub fn serve(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let handle = *ctx.dll().services.get(&thread).ok_or(state("装置の無い通知のスレッド"))?;
    for _ in 0..RETRIES {
        let wave = ctx.dll().waves.get(&handle).ok_or(state("装置が無い"))?;
        if !wave.closed {
            settle(ctx, handle)?;
        }
        let (winmm, core, env) = ctx.parts();
        let wave = winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
        if let (Some((message, param)), Notify::Function { proc_addr, instance }) = (wave.calls.front().copied(), wave.notify) {
            wave.calls.pop_front();
            let args = callback_args([handle, message, param], instance);
            return Ok(Reply::Call(Callback { target: proc_addr, args, then: Then::Service }));
        }
        if wave.closed {
            let wave = winmm.waves.remove(&handle).ok_or(state("装置が無い"))?;
            winmm.services.remove(&thread);
            env.kernel.release_object(core.process, wave.wake)?;
            env.kernel.terminate_thread(thread, kome::ExitCode::new(0))?;
            return Ok(Reply::Ended);
        }
        let deadline = match wave.device.next_due() {
            Some(due) => Deadline::At(due),
            None => Deadline::Never,
        };
        if let Some(blocked) = needs::sleep(env, thread, wave.wake, deadline)? {
            return Ok(blocked);
        }
    }
    Err(state("通知のスレッドの待ちが何も無いのに解け続けた"))
}
