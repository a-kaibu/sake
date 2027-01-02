//! メッセージとタイマの関数: 送る (手続きを直に呼ぶ)、投函する、取り出す (待つ)、配る、タイマ。

use sake_user32_core::dispatching::{Delivery, Destination, Posted, Refusal, Registration, Route, route};
use sake_user32_core::retrieving::{Failed, Looking, Lookup, Taken, Wait};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use core::fmt::Debug;
use sake::win::args::MessageNumber;
use crate::cases::User32Case;
use sake::win::{ctx::Ctx, portable::MsgAt};
use crate::User;
use crate::seq::Words;
use kome::{SignalMode, SignalOp, SignalSpec, ThreadId};

pub(crate) mod queued;
mod dispatcher;
mod send;

pub use dispatcher::Dispatcher;
use super::paint::PaintSender;
use super::api::send;
pub(crate) use send::{observed, timing};
pub use send::{CopiedBack, Passing, procedure_words, write_back};
pub(crate) use send::sending;
use super::retrieve::{How, Out, Retrieve, retrieve_with};
pub(crate) use super::message::read_msg;
use super::message::words;
use super::{Encoding, Filter, Hwnd, Message, Queue, TickCount, WM_TIMER};
use sake::end::{End, or_limit};

use sake::win::api::{FALSE, unsupported};
use crate::then::UserThen;
use sake::win::callback::{Arg, Callback};
use sake::win::{Env, Reply, state};

pub(super) use sake_user32_core::retrieving::THREAD_ONLY;

/// `thread` の列を、無ければ作る。
///
/// # 契約
/// - 拒む: 起こす合図を作れなければ `End` で何も変えない
/// - 後: `thread` のメッセージの列がある (無ければ起こす合図を `thread` のプロセスに作る。別のプロセスのスレッドの列も同じ) @test(sake::guests childproc::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 借りるだけで、kome の `create_object` は失敗では何も作らない (kome の契約)
pub(crate) fn ensure_queue(user: &mut User, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
    if !user.queues.contains(&thread) {
        let process = env.kernel.process_of(thread).map_err(End::from)?;
        let spec = SignalSpec::new(SignalMode::Consume, 1);
        let wake = or_limit(env.kernel.create_object(process, spec))?.map_err(End::Limit)?;
        user.queues.insert(thread, Queue::new(wake, env.kernel.now()));
    }
    Ok(())
}

/// 文脈の DLL の `thread` の列を、無ければ作る ([`ensure_queue`])。
///
/// # 契約
/// - 拒む: [`ensure_queue`] の拒むもの
/// - 後: `thread` のメッセージの列がある @test(the_gui_scenario_matches_windows)
/// - 失敗: 変えうる ctx — [`ensure_queue`] に従う
pub(crate) fn ensure_queue_in(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<(), End> {
    let (user, _, env) = ctx.parts();
    ensure_queue(user, env, thread)
}

/// `thread` の列を貸す。
pub(crate) fn queue(user: &mut User, thread: ThreadId) -> Result<&mut Queue, End> {
    user.queues.get_mut(&thread).ok_or(state("メッセージの列が無い"))
}

/// `thread` の列へ積み、待っている GetMessageA へ知らせる。
pub fn post(user: &mut User, env: &mut Env<'_>, thread: ThreadId, message: Message) -> Result<(), End> {
    ensure_queue(user, env, thread)?;
    let entry = queue(user, thread)?;
    entry.post(message);
    let wake = entry.wake;
    signal_from(env, thread, wake)
}

/// ウィンドウ `hwnd` の持ち主のスレッドの列へ、今の時刻とカーソルの位置でメッセージを積む。無いウィンドウなら何もしない。
///
/// # 契約
/// - 拒む: 列に積めなければ `End`
/// - 後: ウィンドウがあれば持ち主の列に積んだ @test(sake::guests dxginotify::the_default_host_matches_windows)
pub fn post_to_window(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd, Words { message, wparam, lparam }: Words) -> Result<(), End> {
    let Some(owner) = user.window(hwnd.0).map(|window| window.thread) else { return Ok(()) };
    let time = TickCount::at(env.kernel.now());
    let pt = user.desktop.cursor;
    post(user, env, owner, Message { hwnd: hwnd.0, message, wparam: u64::from(wparam), lparam: sake_user32_core::message::signed(lparam), time, pt })
}

/// スレッド `thread` (どのプロセスのものでも) のプロセスから、資源 `object` の印を立てる (列や答えの待ちを起こす)。
///
/// # 契約
/// - 拒む: kome が知らないスレッドか、kome の失敗なら `End`
/// - 後: `thread` のプロセスから `object` の印を一つ立てる @test(sake::guests childproc::the_default_host_matches_windows)
/// - 失敗: 変えうる env — kome の失敗
pub(crate) fn signal_from(env: &mut Env<'_>, thread: ThreadId, object: kome::ObjectId) -> Result<(), End> {
    let owner = env.kernel.process_of(thread).map_err(End::from)?;
    env.kernel.signal(owner, object, SignalOp::Set(1))?;
    Ok(())
}

/// GetMessage と PeekMessage の借りる状態。
pub(crate) fn looking<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Looking<'a> {
    Looking { windows: &ctx.dll().windows }
}

impl Carry<User> for Lookup {
    /// # 契約
    /// - 拒む: 取り出せないか、[`super::imewnd::missing`] の拒むハンドルなら `End`
    /// - 後: 無効なウィンドウの答えを返すか、取り出す (待つ) @test(sake::guests msgwide::the_default_host_matches_windows)
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, _: Keep<N>) -> Result<Carried<(), N>, End> {
        let thread = ctx.at().thread;
        let reply = match self {
            Lookup::Missing { hwnd, answer } => {
                let value = match answer {
                    Failed::Error => u32::MAX,
                    Failed::Nothing => FALSE,
                };
                super::imewnd::missing(ctx, hwnd, crate::imewnd::Answer(value))?
            }
            Lookup::Take { out, filter, wait } => {
                let how = match wait {
                    Wait::Block => How::Get,
                    Wait::Poll(taken) => How::Peek { remove: taken == Taken::Removed },
                };
                retrieve_with(ctx, thread, Retrieve::new(Out::Guest(out), filter, how))?
            }
        };
        Ok(Carried::Later(reply))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("メッセージの取り出しは頼みから戻らない"))
    }
}

/// GetMessageA の取り出し (待ちが解けた後も)。
pub(crate) fn retrieve(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, out: Out, filter: Filter) -> Result<Reply, End> {
    retrieve_with(ctx, thread, Retrieve::new(out, filter, How::Get))
}

/// 登録していない TIMERPROC の WM_TIMER、別のスレッドのウィンドウ、W 版のウィンドウへの文字を運ぶメッセージ、[`super::menu::set::rendering_lost`] の拒む WM_DWMNCRENDERINGCHANGED (0) は止まる。
/// TIMERPROC のある WM_TIMER はそれを呼ぶ。キャレットの点滅は反転して 0。hwnd が 0 なら 0。無効なウィンドウは INVALID_WINDOW_HANDLE で 0。そうでなければ手続きを呼び、その値を返す (WM_PAINT は [`super::paint::painted`] の後で、WM_DWMNCRENDERINGCHANGED (0) は枠を変えてから)。MSG を読めなければ access violation。
#[flux_rs::spec(fn(&mut Ctx<User>, (MsgAt,)) -> Result<Reply, End>)]
pub(super) fn dispatch_message_a(ctx: &mut Ctx<'_, '_, User>, (msg,): (MsgAt,)) -> Result<Reply, End> {
    dispatch_message(ctx, Encoding::Ansi, msg)
}

/// DispatchMessageA と DispatchMessageW の共通。
///
/// # 契約
/// - 拒む: 登録していない TIMERPROC の WM_TIMER、別のスレッドのウィンドウ、文字種の違うウィンドウへの文字を運ぶメッセージなら `End`
/// - 後: TIMERPROC のある WM_TIMER はそれを呼ぶ。hwnd が 0 なら 0。無効なウィンドウは INVALID_WINDOW_HANDLE で 0。そうでなければ手続きを呼び、その値を返す。MSG を読めなければ access violation @test(sake::guests msgwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, MsgAt) -> Result<Reply, End>)]
pub(super) fn dispatch_message(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, msg: MsgAt) -> Result<Reply, End> {
    match read_msg(ctx, msg)? {
        Ok(message) => dispatch(ctx, message, Dispatcher::Guest(encoding)),
        Err(reply) => Ok(reply),
    }
}

/// メッセージ `message` を `caller` の代わりに宛先の手続きへ送る。
///
/// # 契約
/// - 拒む: 登録していない TIMERPROC の WM_TIMER、別のスレッドのウィンドウ、文字種の違うウィンドウへの文字を運ぶメッセージなら `End`
/// - 後: [`dispatch_message`] の、メッセージを読んだ後の処理 @test(sake::guests dxmenu::the_default_host_matches_windows)
pub(super) fn dispatch(ctx: &mut Ctx<'_, '_, User>, posted: Message, caller: Dispatcher) -> Result<Reply, End> {
    let at = ctx.at();
    let encoding = caller.encoding();
    let api = encoding.pick("DispatchMessageA", "DispatchMessageW");
    // WM_TIMER の wParam はタイマの番号 (UINT_PTR) で、そのまま手続きへ渡す。
    let timer = posted.message == WM_TIMER;
    let (hwnd, Words { message, wparam, lparam }) = (posted.hwnd, words(api, Message { wparam: if timer { 0 } else { posted.wparam }, ..posted })?);
    let carried = if timer { Arg::Exact(posted.wparam) } else { Arg::Value(wparam) };
    let seen = Posted { hwnd, message, wparam, lparam };
    let registered = ctx.dll().timers.iter().any(|timer| timer.thread == at.thread && timer.hwnd == hwnd && timer.id == posted.wparam && timer.proc_addr == lparam);
    let registration = if registered { Registration::Registered } else { Registration::Unknown };
    let destination = match ctx.dll().window(hwnd) {
        None => Destination::Missing,
        Some(window) if window.thread == at.thread => Destination::Own,
        Some(_) => Destination::Foreign,
    };
    let delivery = match route(seen, registration, destination).map_err(|refusal| unsupported(api, refused(refusal)))? {
        Route::Timer { proc_addr } => {
            let now = TickCount::at(ctx.now()).get();
            let args = vec![Arg::Value(hwnd), Arg::Value(WM_TIMER), carried, Arg::Value(now)];
            // 手続きの EAX をそのまま返す (TIMERPROC は値を返さない型だが、Windows 実機はそうする)。
            return Ok(Reply::Call(Callback { target: proc_addr, args: args.into(), then: caller.then() }));
        }
        Route::Blink => {
            super::control::caret::blink(ctx, Hwnd(hwnd))?;
            return Ok(Reply::Return(0));
        }
        Route::Nothing => return Ok(Reply::Return(0)),
        Route::Missing => return super::imewnd::missing(ctx, hwnd, crate::imewnd::Answer(0)),
        Route::Deliver(delivery) => delivery,
    };
    super::wintext::same_encoding(ctx, api, encoding, Hwnd(hwnd), (MessageNumber(message), sake::win::portable::MessageWparam(u64::from(wparam))))?;
    if message == super::defproc::WM_DWMNCRENDERINGCHANGED {
        if let Some(reframing) = ctx.dll_mut().marks.take_reframing(Hwnd(hwnd)) {
            return super::display::occupy::reframed(ctx, Hwnd(hwnd), reframing, wparam, caller);
        }
    }
    let then = match delivery {
        Delivery::RenderingLost => return super::menu::set::rendering_lost(ctx, api, Hwnd(hwnd), caller),
        Delivery::Paint => UserThen::Painted { hwnd: Hwnd(hwnd), sender: PaintSender::Dispatch(caller) }.then(),
        Delivery::Plain => caller.then(),
    };
    super::api::deliver(ctx, Hwnd(hwnd), message, carried, Arg::Value(lparam), then)
}

/// 配れない訳の、止める形。
const fn refused(refusal: Refusal) -> User32Case {
    match refusal {
        Refusal::TimerWithoutProc => User32Case::TimerWithoutProc,
        Refusal::OtherThreadWindow => User32Case::MessageToOtherThreadWindow,
    }
}
