//! IMediaEvent の出来事の列と、そのイベントのハンドル。規則は Windows 実機 (guest/graphevent.golden)。
//!
//! 終わりの出来事は、時刻が過ぎたことを次の呼び出しで列に足す ([`sync`])。イベントは列が空でなければ立て、空なら下ろして終わりの時刻に
//! kome のタイマで立てる ([`reflect`])。

use kome::{Deadline, ExitCode, Instant, Interruptible, ObjectId, SignalOp, ThreadId, TimerId, WaitMode, WaitStart};
use sake_save::Save;

use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::{Pending, Reply};
use sake::win::api::{At, Dll, unsupported};
use sake::win::args::{ComObject, Millis, Number};
use sake::win::ctx::Ctx;
use sake::win::leaf::{Loans, enter};
use sake::win::{Env, Windows};
use sake::win::handles::Handle;
use sake::win::ole32::com::S_OK;
use sake::win::error::WinError;

use super::Quartz;
use super::cases::QuartzCase;
use super::music::{Waiting, graph};
use super::needs;
use super::notices::{EC_CLOCK_CHANGED, EC_COMPLETE, EC_PAUSED, Notices};
use super::playback::Completion;

/// E_ABORT (期限までに出来事が無い)。
const E_ABORT: u32 = 0x8000_4004;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// AM_MEDIAEVENT_NONOTIFY。
const NO_NOTIFY: u32 = 1;

/// 出来事のイベント (ゲストの quartz.dll が GetEventHandle で返すもの) と、終わりの時刻にそれを立てるタイマ。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Lamp {
    #[save(1)]
    object: ObjectId,
    #[save(2)]
    timer: TimerId,
}

/// SetNotifyWindow の宛先。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Window {
    #[save(1)]
    hwnd: u32,
    #[save(2)]
    message: u32,
    #[save(3)]
    data: u32,
}

/// GetEvent の引数の書き先。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Out {
    /// 出来事の番号。
    #[save(1)]
    pub(super) code: Va,
    /// 一つ目の値。
    #[save(2)]
    pub(super) first: Va,
    /// 二つ目の値。
    #[save(3)]
    pub(super) second: Va,
    /// 待ちの期限 (無限なら無し)。
    #[save(4)]
    pub(super) until: Option<Instant>,
}

/// フィルタグラフ `this` の出来事の列。
fn notices<'c>(ctx: &'c mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<Option<&'c mut Notices>, End> {
    let Some((stream, _)) = graph(ctx, api, this)?.song else { return Ok(None) };
    Ok(Some(ctx.dll_mut().notices.entry(stream).or_default()))
}

/// 列に出来事 `code` を足す (通知を止めていれば足さない)。
pub(super) fn emit(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32, code: u32) -> Result<(), End> {
    if graph(ctx, api, this)?.flags & NO_NOTIFY == 0
        && let Some(queue) = notices(ctx, api, this)?
    {
        queue.push(code);
        announce(ctx, api, this)?;
    }
    Ok(())
}

/// 宛先があれば、知らせのメッセージを一つ投函する。
fn announce(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<(), End> {
    let window = graph(ctx, api, this)?.window;
    if let Some(window) = window {
        needs::post(ctx, window.hwnd, window.message, window.data)?;
    }
    Ok(())
}

/// 再生の状態を変えた後: イベントを合わせ、投函するスレッドを起こして期限を取り直させる。
pub(super) fn reschedule(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<(), End> {
    reflect(ctx, api, this)?;
    let service = graph(ctx, api, this)?.service;
    if let Some((_, wake)) = service {
        ctx.raise_signal(wake)?;
    }
    Ok(())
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
        sync(ctx, API, this)?;
        reflect(ctx, API, this)?;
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

/// 止まっていたグラフを動かした: 初めての一度は EC_CLOCK_CHANGED、続けて EC_PAUSED。
pub(super) fn left_stop(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<(), End> {
    if !graph(ctx, api, this)?.clocked {
        emit(ctx, api, this, EC_CLOCK_CHANGED)?;
        graph(ctx, api, this)?.clocked = true;
    }
    emit(ctx, api, this, EC_PAUSED)
}

/// 終わりの時刻を過ぎていれば EC_COMPLETE を列に足す。
pub(super) fn sync(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<(), End> {
    let now = ctx.now();
    let reached = graph(ctx, api, this)?.song.as_mut().is_some_and(|(_, playback)| playback.completion(now) == Completion::Reached);
    if reached {
        emit(ctx, api, this, EC_COMPLETE)?;
    }
    Ok(())
}

/// 終わりの知らせが列にあるか。
pub(super) fn completes(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<bool, End> {
    Ok(notices(ctx, api, this)?.is_some_and(|queue| queue.completes()))
}

/// 0 ミリ秒の終わりの待ち: 一番古い出来事を一つ取り出し、それが EC_COMPLETE だったか。
pub(super) fn poll_completion(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<bool, End> {
    let found = notices(ctx, api, this)?.and_then(Notices::pop) == Some(EC_COMPLETE);
    reflect(ctx, api, this)?;
    Ok(found)
}

/// 待てる終わりの待ち: EC_COMPLETE まで取り出して捨て、あったか。
pub(super) fn drain_to_completion(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<bool, End> {
    let found = notices(ctx, api, this)?.is_some_and(Notices::drain_to_completion);
    reflect(ctx, api, this)?;
    Ok(found)
}

/// イベントを列の様子に合わせる。
pub(super) fn reflect(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<(), End> {
    let Some(lamp) = graph(ctx, api, this)?.lamp else { return Ok(()) };
    let due = graph(ctx, api, this)?.song.and_then(|(_, playback)| playback.due());
    let waiting = notices(ctx, api, this)?.is_some_and(|queue| !queue.is_empty());
    let process = ctx.core().process;
    let kernel = &mut *ctx.env().kernel;
    kernel.signal(process, lamp.object, SignalOp::Set(u64::from(waiting)))?;
    match due {
        Some(due) if !waiting => {
            or_limit(kernel.arm_timer(lamp.timer, due, None))?.map_err(End::Limit)?;
        }
        _ => {
            kernel.disarm_timer(lamp.timer)?;
        }
    }
    Ok(())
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

/// グラフの解放でイベントを放す。
pub(super) fn put_out(ctx: &mut Ctx<'_, '_, Quartz>, lamp: Option<Lamp>) -> Result<(), End> {
    let Some(lamp) = lamp else { return Ok(()) };
    let process = ctx.core().process;
    ctx.env().kernel.drop_timer(lamp.timer)?;
    ctx.env().kernel.release_object(process, lamp.object)?;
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
    let Some(code) = notices(ctx, api, this)?.and_then(Notices::pop) else { return Ok(None) };
    reflect(ctx, api, this)?;
    told(ctx, out, code, S_OK).map(Some)
}

/// 出来事が来るか期限まで、呼んだスレッドを止める。
fn block(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32, out: Out) -> Result<Reply, End> {
    let lamp = graph(ctx, api, this)?.lamp.ok_or(unsupported(api, QuartzCase::NotAnEvent))?;
    reflect(ctx, api, this)?;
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
    sync(ctx, api, this)?;
    if let Some(reply) = taken(ctx, api, this, out)? {
        return Ok(reply);
    }
    if out.until.is_some_and(|until| ctx.now() >= until) {
        reflect(ctx, api, this)?;
        return told(ctx, out, 0, E_ABORT);
    }
    block(ctx, api, this, out)
}

/// GetEvent の待ちが解けた。
pub(super) fn woken(ctx: &mut Ctx<'_, '_, Quartz>, waiting: Waiting, out: Out) -> Result<Reply, End> {
    woken_with(ctx, "IMediaEvent::GetEvent", waiting.graph, out)
}

/// IMediaEvent::GetEvent。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 一番古い出来事の番号を書き、値の二つに 0 を書いて S_OK。出来事が無く待たないか期限が来れば番号も 0 で E_ABORT。他は出来事か期限まで呼んだスレッドを止める @test(sake::guests graphevent::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出した後で書く途中か、待ちを始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Va, Va, Va, Millis)) -> Result<Reply, End>)]
pub(super) fn get_event(ctx: &mut Ctx<'_, '_, Quartz>, (this, code, first, second, millis): (ComObject, Va, Va, Va, Millis)) -> Result<Reply, End> {
    const API: &str = "IMediaEvent::GetEvent";
    sync(ctx, API, this.0)?;
    let out = Out { code, first, second, until: None };
    if let Some(reply) = taken(ctx, API, this.0, out)? {
        return Ok(reply);
    }
    if millis.0 == 0 {
        return told(ctx, out, 0, E_ABORT);
    }
    let until = match needs::deadline(ctx, millis.0) {
        Deadline::Never => None,
        Deadline::At(at) => Some(at),
    };
    block(ctx, API, this.0, Out { until, ..out })
}

/// IMediaEventEx::SetNotifyFlags。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、出来事の残る列がある時の AM_MEDIAEVENT_NONOTIFY は `End`
/// - 後: 0 か AM_MEDIAEVENT_NONOTIFY を覚えて S_OK、他は E_INVALIDARG @test(sake::guests graphevent::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn set_notify_flags(ctx: &mut Ctx<'_, '_, Quartz>, (this, flags): (ComObject, Number)) -> Result<Reply, End> {
    const API: &str = "IMediaEventEx::SetNotifyFlags";
    if flags.0 & !NO_NOTIFY != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if flags.0 != 0 && notices(ctx, API, this.0)?.is_some_and(|queue| !queue.is_empty()) {
        return Err(unsupported(API, QuartzCase::NoticesDropped));
    }
    graph(ctx, API, this.0)?.flags = flags.0;
    Ok(Reply::Return(S_OK))
}

/// IMediaEventEx::SetNotifyWindow。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 宛先が NULL なら投函をやめ、他は覚えて、並んだ出来事があれば一つ投函して最後のエラーを 0 にする。以後は並ぶたびに一つ投函する。S_OK @test(sake::guests graphevent::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Number, Number, Number)) -> Result<Reply, End>)]
pub(super) fn set_notify_window(ctx: &mut Ctx<'_, '_, Quartz>, (this, hwnd, message, data): (ComObject, Number, Number, Number)) -> Result<Reply, End> {
    const API: &str = "IMediaEventEx::SetNotifyWindow";
    sync(ctx, API, this.0)?;
    let window = (hwnd.0 != 0).then_some(Window { hwnd: hwnd.0, message: message.0, data: data.0 });
    graph(ctx, API, this.0)?.window = window;
    if window.is_none() {
        return Ok(Reply::Return(S_OK));
    }
    if graph(ctx, API, this.0)?.service.is_none() {
        let (thread, wake) = needs::spawn_notifier(ctx)?;
        ctx.dll_mut().services.insert(thread, (this.0, wake));
        graph(ctx, API, this.0)?.service = Some((thread, wake));
    }
    reschedule(ctx, API, this.0)?;
    if notices(ctx, API, this.0)?.is_some_and(|queue| !queue.is_empty()) {
        announce(ctx, API, this.0)?;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(S_OK))
}
