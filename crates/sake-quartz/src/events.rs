//! IMediaEvent の出来事の列と、そのイベントのハンドル。規則は Windows 実機 (guest/graphevent.golden)。
//!
//! 終わりの出来事は、時刻が過ぎたことを次の呼び出しで列に足す ([`sync`])。イベントは列が空でなければ立て、空なら下ろして終わりの時刻に
//! kome のタイマで立てる ([`reflect`])。

use sake_quartz_core::controls::View;
use sake_quartz_core::events::{Effect, reflect, sync};
use sake_quartz_core::waiting::{Host, Told};
use sake::host::{Output, Sound};
use sake::win::args::ComObject;
use sake::win::step::{Arrived, Carried, Carry, Halt, Keep, ended};
use sake_winapi::wait::Wait;
use super::view::controls;
use kome::{Deadline, ExitCode, Interruptible, ObjectId, SignalOp, ThreadId, WaitMode, WaitStart};
use sake_save::Save;

use sake::end::{End, or_limit};
use sake::win::{Pending, Reply};
use sake::win::api::At;
use sake::win::ctx::Ctx;
use sake::win::leaf::{Loans, enter};
use sake::win::{Env, Windows};

use super::Quartz;
use super::music::graph;
use super::needs;


/// 純粋な形の `run` を今の状態に当て、ホストにさせることを順に果たす。
pub(super) fn acted<T>(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, run: impl FnOnce(&mut View<'_>, &mut Vec<Effect>) -> Result<T, Halt>) -> Result<T, End> {
    let mut effects = Vec::new();
    let value = run(&mut controls(ctx), &mut effects).map_err(|halt| ended(api, halt))?;
    for effect in effects {
        perform(ctx, effect)?;
    }
    Ok(value)
}

/// `effect` を果たす。
pub(super) fn perform(ctx: &mut Ctx<'_, '_, Quartz>, effect: Effect) -> Result<(), End> {
    match effect {
        Effect::Play { stream, at, from, file } => ctx.env().outputs.push(Output::Sound(Sound::Music { stream, at, from, file })),
        Effect::Close(stream) => ctx.env().outputs.push(Output::Sound(Sound::Close { stream })),
        Effect::Post(window) => needs::post(ctx, window.hwnd, window.message, window.data)?,
        Effect::Lamp { lamp, waiting, due } => {
            let process = ctx.core().process;
            let kernel = &mut *ctx.env().kernel;
            kernel.signal(process, lamp.object, SignalOp::Set(u64::from(waiting)))?;
            match due {
                Some(due) => {
                    or_limit(kernel.arm_timer(lamp.timer, due, None))?.map_err(End::Limit)?;
                }
                None => {
                    kernel.disarm_timer(lamp.timer)?;
                }
            }
        }
        Effect::Wake(wake) => ctx.raise_signal(wake)?,
    }
    Ok(())
}

impl Carry<Quartz> for Effect {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Quartz>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        perform(ctx, self)?;
        Ok(Carried::Now(0, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(sake::win::state("quartz の出来事の頼みは待たない"))
    }
}

/// 待ちが解け続けるのを数える上限。
const RETRIES: usize = 8;

impl Carry<Quartz> for Host {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Quartz>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let told = match self {
            Self::Do(effect) => {
                perform(ctx, effect)?;
                Told::Nothing
            }
            Self::Until(millis) => Told::Until(match needs::deadline(ctx, millis) {
                Deadline::Never => None,
                Deadline::At(at) => Some(at),
            }),
            Self::Peeked => {
                needs::peeked(ctx, "IMediaEvent::WaitForCompletion")?;
                Told::Nothing
            }
            Self::Wait(wait) => {
                return Ok(match wait.carry(ctx, keep)? {
                    Carried::Now(woken, keep) => Carried::Now(Told::Woke(woken), keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
        };
        Ok(Carried::Now(told, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        <Wait as Carry<Quartz>>::received(arrived).map(Told::Woke)
    }
}

/// 投函するスレッドの一回分。自分のスレッドでなければ `None`。
pub(super) fn service(loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), thread: ThreadId) -> Result<Option<Reply>, End> {
    let eip = Windows::wave_service_gate();
    let mut ctx = enter::<Quartz>(loans, process, At { thread, eip })?;
    let Some(&(this, wake)) = ctx.dll().services.get(&thread) else { return Ok(None) };
    serve(&mut ctx, this, wake).map(Some)
}

/// [`service`] の本体: 終わりの時刻を過ぎていれば知らせを並べ、次の期限か起こす印まで待つ。
fn serve(ctx: &mut Ctx<'_, '_, Quartz>, this: u32, wake: ObjectId) -> Result<Reply, End> {
    const API: &str = "IMediaEventEx::SetNotifyWindow";
    let thread = ctx.thread();
    // 解放したグラフの番地を次のグラフが使っても、古いスレッドは引き継がない。
    if ctx.dll().graphs.kind(this).and_then(|graph| graph.service) != Some((thread, wake)) {
        ctx.dll_mut().services.remove(&thread);
        let process = ctx.process();
        ctx.env().kernel.release_object(process, wake)?;
        ctx.env().kernel.terminate_thread(thread, ExitCode::new(0))?;
        return Ok(Reply::Ended);
    }
    for _ in 0..RETRIES {
        acted(ctx, API, |view, effects| {
            sync(view, ComObject(this), effects)?;
            reflect(view, ComObject(this), effects)
        })?;
        let due = graph(ctx, API, this)?.song.and_then(|(_, playback)| playback.due());
        let deadline = match due {
            Some(at) => Deadline::At(at),
            None => Deadline::Never,
        };
        match or_limit(ctx.env().kernel.wait(thread, &[wake], WaitMode::Any, deadline, Interruptible::No))? {
            Ok(WaitStart::Blocked) => return Ok(Reply::Block(Pending::Service)),
            Ok(WaitStart::Done(_)) => {}
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(sake::win::state("知らせの待ちが何も無いのに解け続けた"))
}

