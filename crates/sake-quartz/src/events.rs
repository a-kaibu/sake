//! IMediaEvent の出来事の列と、そのイベントのハンドル。規則は Windows 実機 (guest/graphevent.golden)。
//!
//! 終わりの出来事は、時刻が過ぎたことを次の呼び出しで列に足す ([`sync`])。イベントは列が空でなければ立て、空なら下ろして終わりの時刻に
//! kome のタイマで立てる ([`reflect`])。

mod settings;
pub(super) use self::settings::{get_event, set_notify_window};
use sake_quartz_core::controls::View;
use sake_quartz_core::events::{Effect, reflect, sync, take_notice};
use sake::host::{Output, Sound};
use sake::win::args::ComObject;
use sake::win::step::{Arrived, Carried, Carry, Halt, Keep, ended};
use super::view::controls;
use sake_quartz_core::graph::{Lamp, Window};
use kome::{Deadline, ExitCode, Instant, Interruptible, ObjectId, SignalOp, ThreadId, WaitMode, WaitStart};
use sake_save::Save;

use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::{Pending, Reply};
use sake::win::api::{At, Dll, unsupported};
use sake::win::ctx::Ctx;
use sake::win::leaf::{Loans, enter};
use sake::win::{Env, Windows};
use sake::win::handles::Handle;
use sake::win::ole32::com::S_OK;

use super::Quartz;
use sake_quartz_core::cases::QuartzCase;
use super::music::{Waiting, graph};
use super::needs;

/// E_ABORT (期限までに出来事が無い)。
const E_ABORT: u32 = 0x8000_4004;

/// GetEvent の引数の書き先。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Out {
    /// 出来事の番号。
    pub(super) code: Va,
    /// 一つ目の値。
    pub(super) first: Va,
    /// 二つ目の値。
    pub(super) second: Va,
    /// 待ちの期限 (無限なら無し)。
    pub(super) until: Option<Instant>,
}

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
fn perform(ctx: &mut Ctx<'_, '_, Quartz>, effect: Effect) -> Result<(), End> {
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

/// 時刻が無ければ (終わりが来ないか、待ちが無限なら) 期限の無い待ち。
const fn deadline_at(at: Option<Instant>) -> Deadline {
    match at {
        Some(at) => Deadline::At(at),
        None => Deadline::Never,
    }
}

/// 待ちが解け続けるのを数える上限。
const RETRIES: usize = 8;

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
        let deadline = deadline_at(due);
        match or_limit(ctx.env().kernel.wait(thread, &[wake], WaitMode::Any, deadline, Interruptible::No))? {
            Ok(WaitStart::Blocked) => return Ok(Reply::Block(Pending::Service)),
            Ok(WaitStart::Done(_)) => {}
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(sake::win::state("知らせの待ちが何も無いのに解け続けた"))
}

/// グラフ `this` の出来事をゲストのイベント `noticed` に表す。
pub(super) fn attach(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32, noticed: Handle) -> Result<(), End> {
    let object = ctx.core().event(noticed.0).ok_or(unsupported(api, QuartzCase::NotAnEvent))?;
    let process = ctx.core().process;
    let timer = or_limit(ctx.env().kernel.create_timer(process, object))?.map_err(End::Limit)?;
    or_limit(ctx.env().kernel.retain_object(process, object))?.map_err(End::Limit)?;
    graph(ctx, api, this)?.lamp = Some(Lamp { object, timer });
    Ok(())
}

/// `value` を `at` へ書く。
fn put(ctx: &mut Ctx<'_, '_, Quartz>, at: Va, value: u32) -> Result<Result<(), Reply>, End> {
    ctx.write_or_raise(at, &value.to_le_bytes())
}

/// 出来事 `code` を書いて `result` を返す。値の二つは 0。
fn told(ctx: &mut Ctx<'_, '_, Quartz>, out: Out, code: u32, result: u32) -> Result<Reply, End> {
    for (at, value) in [(out.code, code), (out.first, 0), (out.second, 0)] {
        if let Err(reply) = put(ctx, at, value)? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(result))
}

/// 列の出来事を取り出して答える。無ければ `None`。
fn taken(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32, out: Out) -> Result<Option<Reply>, End> {
    let Some(code) = acted(ctx, api, |view, effects| take_notice(view, ComObject(this), effects))? else { return Ok(None) };
    told(ctx, out, code, S_OK).map(Some)
}

/// 出来事が来るか期限まで、呼んだスレッドを止める。
fn block(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32, out: Out) -> Result<Reply, End> {
    let lamp = graph(ctx, api, this)?.lamp.ok_or(unsupported(api, QuartzCase::NotAnEvent))?;
    acted(ctx, api, |view, effects| reflect(view, ComObject(this), effects))?;
    let deadline = deadline_at(out.until);
    let thread = ctx.thread();
    match or_limit(ctx.env().kernel.wait(thread, &[lamp.object], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Blocked) => {
            ctx.dll_mut().waiting.insert(thread, Waiting { graph: this, code: out.code, peeks: None, taking: Some(out) });
            Ok(Reply::Block(Pending::Leaf(Dll::Quartz)))
        }
        Ok(WaitStart::Done(_)) => woken_with(ctx, api, this, out),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 待ちが解けた後の GetEvent の答え。
fn woken_with(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32, out: Out) -> Result<Reply, End> {
    acted(ctx, api, |view, effects| sync(view, ComObject(this), effects))?;
    if let Some(reply) = taken(ctx, api, this, out)? {
        return Ok(reply);
    }
    if out.until.is_some_and(|until| ctx.now() >= until) {
        acted(ctx, api, |view, effects| reflect(view, ComObject(this), effects))?;
        return told(ctx, out, 0, E_ABORT);
    }
    block(ctx, api, this, out)
}

/// GetEvent の待ちが解けた。
pub(super) fn woken(ctx: &mut Ctx<'_, '_, Quartz>, waiting: Waiting, out: Out) -> Result<Reply, End> {
    woken_with(ctx, "IMediaEvent::GetEvent", waiting.graph, out)
}
