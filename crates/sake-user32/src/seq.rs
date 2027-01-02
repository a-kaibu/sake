//! 順に送るメッセージの列: 活性化・フォーカス・表示の変化が手続きへ送るメッセージを、一つずつ
//! 送っては戻りを待ち、最後に関数の結果を返す。
//!
//! 列の段 ([`Step`]) には、メッセージを送る段のほかに、その時点の状態で中身が決まる段
//! (フォーカスを移す、外す) と、状態を変える段 ([`Effect`]) がある。同じスレッドの関数
//! (ShowWindow など) は列をその場で処理し、他から来た変化 (ホストのフォーカス、別のスレッドの
//! 活性化) は相手のスレッドの [`super::Queue::incoming`] に積まれ、そのスレッドがメッセージを
//! 取り出すときに処理される。
//!
//! Windows 実機の順 (guest/input.golden): 活性化は WM_ACTIVATEAPP・WM_NCACTIVATE・WM_ACTIVATE の
//! 後にフォーカスを移し (DefWindowProcA の WM_ACTIVATE が移す。手続きが移さなければ、戻った後に
//! 移す)、フォーカスを移すと WM_IME_SETCONTEXT・WM_SETFOCUS を、外すと WM_KILLFOCUS・
//! WM_IME_SETCONTEXT を送る。

mod coords;
mod answers;
mod calc;
mod check;
mod finish;
mod returned;
mod effect;
mod focus;
pub(crate) mod outgoing;
mod param;
mod place;
pub(crate) mod step;

pub use check::{Check, Expect, Send};
pub use outgoing::Words;
pub(crate) use returned::returned;
use finish::finish;

pub(super) use self::coords::{needs_paint, window_bounds};
pub(super) use self::focus::{refocus, release};
pub use self::effect::{Effect, Hold};
pub use self::place::{SWP_NOCLIENTMOVE, SWP_NOCLIENTSIZE};
pub use sake_user32_core::focus::Focus;
pub use self::step::{Done, Picture, Step};
use self::param::Lent;
use sake_save::Save;
use sake_user32_core::answered::Fixed;
use sake_num::{Absent, OrAbsent};
use self::focus::{drop_focus, focus, focus_if_none, settled, unfocus};
pub use sake_user32_core::windowpos::{WindowPos, position};
use self::outgoing::send_now;
use crate::User;
use sake::win::ctx::Ctx;
use std::collections::VecDeque;

use kome::ThreadId;
use super::sent::Sender;
use super::{Hwnd, input};
use sake::end::End;
use sake::win::{Reply, state};

/// WM_SETFOCUS。
pub use sake_user32_core::wm::WM_SETFOCUS;
/// WM_KILLFOCUS。
pub use sake_user32_core::wm::WM_KILLFOCUS;
/// WM_IME_NOTIFY。
pub use sake_user32_core::wm::WM_IME_NOTIFY;
/// WM_IME_SETCONTEXT。
pub use sake_user32_core::wm::WM_IME_SETCONTEXT;
/// WM_IME_SETCONTEXT の lParam (ISC_SHOWUIALL)。
pub const ISC_SHOWUIALL: u32 = 0xC000_000F;

pub use param::Param;

/// 送ったメッセージの、戻りで確かめること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Sent {
    check: Check,
    /// 手続きが変えてはいけない中身と、その種類。
    fixed: Option<(Vec<u8>, Fixed)>,
    /// 送る間だけの GDI のもの (手続きが戻ったら消す)。
    lent: Option<Lent>,
}

/// 送っている途中の列。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Sequence {
    steps: VecDeque<Step>,
    done: Done,
    sent: Option<Sent>,
    /// 段の中で呼んだ API の列が上に積まれていて、それが終われば続きの段を処理するか (ShowWindowAsync の見せる段)。
    calling: bool,
}

const API: &str = "メッセージの列";

/// 列を始める。
///
/// # 契約
/// - 拒む: 段を処理できなければ `End`
/// - 後: スレッドの列の積み重ねに新しい列を積み、送る段で止まるか尽きるまで処理する @test(the_gui_scenario_matches_windows)
/// - 失敗: 変えうる ctx — 列を積んで段を処理する途中で止まる @test(an_unmappable_host_failure_stops_the_run)
/// - 順序: 段を積んだ順に処理し、尽きたら続きへ進む @test(the_window_scenario_translated_matches_windows)
pub(crate) fn run(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, steps: Vec<Step>, done: Done) -> Result<Reply, End> {
    ctx.dll_mut().sequences.entry(thread).or_default().push(Sequence { steps: steps.into(), done, sent: None, calling: false });
    next(ctx, thread)
}

/// ShowWindowAsync が積んだ指定を、取り出すスレッドが ShowWindow と同じに行う。手続きを呼び始めたなら、その答え。
///
/// # 契約
/// - 拒む: ShowWindow の拒む形
/// - 後: 壊れたウィンドウへは何もしない。手続きを呼ぶなら、今の列は呼んだ列が終わってから続く @test(sake::guests showcmds::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 見せる列を始めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, u32) -> Result<Option<Reply>, End>)]
fn show_later(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, command: u32) -> Result<Option<Reply>, End> {
    if ctx.dll().window(hwnd.0).is_none() {
        return Ok(None);
    }
    let depth = ctx.dll().sequences.get(&thread).map(Vec::len).absent(Absent::NotFound, 0);
    let reply = super::input::api::show_window(ctx, (hwnd, sake::win::args::ShowCommand(command)))?;
    let below = depth.checked_sub(1).and_then(|at| ctx.dll_mut().sequences.get_mut(&thread).filter(|stack| stack.len() > depth)?.get_mut(at));
    match below {
        Some(below) => {
            below.calling = true;
            // 見せる指定で手続きを呼んだ後の最後のエラーは 0 になり、隠した後は変わらない (guest/showasync.golden の own.again.take と
            // own.twice.show)。
            if command != super::input::api::SW_HIDE {
                below.steps.push_front(Step::Succeed);
            }
            Ok(Some(reply))
        }
        None if matches!(reply, Reply::Return(_)) => Ok(None),
        None => Err(state("列を持たない見せ方が手続きを呼んだ")),
    }
}

/// 段 `steps` を今のスレッドで送り、終われば `value` を返す。
///
/// # 契約
/// - 拒む: [`run`] の拒むもの
/// - 後: 段の列を始める @test(sake::guests japan::wizlist::the_japanese_host_matches_windows) @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Vec<Step>, u32) -> Result<Reply, End>)]
pub(crate) fn answering(ctx: &mut Ctx<'_, '_, User>, steps: Vec<Step>, value: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    run(ctx, thread, steps, Done::Value(value))
}

/// クライアントに面積の無い子のウィンドウか。更新の領域ができないので、Windows は WM_ERASEBKGND を送らない
/// (guest/rebarshow.golden の empty と、高さ 0 の帯の SetWindowPos)。
fn bare(user: &User, hwnd: Hwnd) -> bool {
    user.window(hwnd.0).is_some_and(|window| {
        let client = window.client();
        matches!(window.family, crate::Family::Child { .. }) && (client.right <= client.left || client.bottom <= client.top)
    })
}

/// 次の段を処理する。送る段で止まり、尽きたら続きへ進む。
pub(crate) fn next(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<Reply, End> {
    loop {
        let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
        let Some(step) = sequence.steps.pop_front() else {
            let ended = ctx.dll_mut().sequences.get_mut(&thread).and_then(Vec::pop).ok_or(state("送っている列が無い"))?;
            return finish(ctx, thread, ended.done);
        };
        let expanded = match step {
            Step::Send(send) => {
                if let Some(receiver) = ctx.dll().window(send.hwnd.0).map(|window| window.thread).filter(|owner| *owner != thread) {
                    return send_across(ctx, thread, receiver, send);
                }
                if send.message == input::WM_ACTIVATE && matches!(send.wparam, Param::Value(input::WA_INACTIVE) | Param::Inactive(_))
                {
                    let moves = ctx.dll().desktop.pointer.moves();
                    if ctx.dll().window(send.hwnd.0).is_some() {
                        let now = ctx.dll_mut().marks.deactivated(send.hwnd, moves).ok_or(state("WM_ACTIVATE の回数が 32 ビットを超えた"))?;
                        let alarms = ctx.dll_mut().deactivate_feeds(send.hwnd, now);
                        input::ring(ctx.env(), alarms)?;
                    }
                }
                if let Check::Erase(erased) = send.check && bare(ctx.dll(), erased) {
                    let paint = ctx.dll_mut().paints.get_mut(erased).ok_or(state("描くウィンドウが無い"))?;
                    paint.erase = false;
                    paint.unerased = false;
                    continue;
                }
                let sender = send.check.sender();
                if let Some(sender) = sender {
                    super::msg::queue(ctx.dll_mut(), thread)?.replying.begin(sender);
                }
                if let Some(reply) = send_now(ctx, thread, send)? {
                    return Ok(reply);
                }
                // 宛先が既に無い。答えを待つ送り手は 0 を受け取る。
                if let Some(sender) = sender {
                    super::msg::queue(ctx.dll_mut(), thread)?.replying.end(sender).ok_or(state("宛先の無い手続きの送り手が一番内側の送り手でない"))?;
                    if let Sender::Waiting(waiting) = sender {
                        let (user, _, env) = ctx.parts();
                        super::sent::answer(user, env, waiting, 0)?;
                    }
                }
                Vec::new()
            }
            Step::Dialog { act, answer } => super::dialog::message::keyed(ctx, act, answer)?,
            Step::List { list, act, answer } => super::inherited::listview::act(ctx, list, act, answer)?,
            Step::Tab { tab, act, answer } => super::inherited::tab::input::act(ctx, tab, act, answer)?,
            Step::TabDraw { hwnd, dc, from } => if let Some(reply) = super::inherited::tab::draw_step(ctx, thread, (hwnd, dc, from))? { return Ok(reply) } else { Vec::new() },
            Step::Finish(value) => {
                let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
                sequence.done = Done::Value(value);
                Vec::new()
            }
            Step::Focus(hwnd) => {
                let steps = focus(ctx, thread, hwnd)?;
                settled(ctx, hwnd, steps)
            }
            Step::FocusIfNone(hwnd) => {
                let steps = focus_if_none(ctx, thread, hwnd)?;
                settled(ctx, hwnd, steps)
            }
            Step::AskIcons(hwnd) => super::caption::ask_icons(ctx.dll_mut(), hwnd),
            Step::LoadCaption => if super::caption::load_caption(ctx.dll_mut()) { vec![Step::Succeed] } else { Vec::new() },
            Step::FocusActivated(hwnd) => focus(ctx, thread, hwnd)?,
            Step::FocusBeforePaint(hwnd) => focus_if_none(ctx, thread, hwnd)?,
            Step::Repaint(hwnd) => super::control::paint::repaint_steps(ctx.dll(), hwnd)?,
            Step::Owner { hwnd, action, update } => super::control::owner_steps(ctx, hwnd, (action, update))?,
            Step::Paint(hwnd) => {
                if needs_paint(ctx.dll(), hwnd) { vec![Step::Send(Send::values(hwnd, Words { message: super::retrieve::WM_PAINT, wparam: 0, lparam: 0 })), Step::Painted(hwnd)] } else { Vec::new() }
            }
            Step::Painted(hwnd) => super::paint::erase_step(ctx.dll(), hwnd).into_iter().collect(),
            Step::Accelerate(route, stage) => super::accel::stage_steps(ctx.dll(), route, stage)?,
            Step::Unfocus => unfocus(ctx, thread),
            Step::DropFocus => drop_focus(ctx, thread),
            Step::Derived { hwnd, dc, stage } => {
                super::derived::paint::advance(ctx, hwnd, dc, stage)?;
                Vec::new()
            }
            Step::CarryShown(hwnd) => super::reshape::carry_shown(ctx, hwnd)?,
            Step::Reframe(hwnd) => super::display::fullscreen::reframe_steps(ctx, hwnd),
            Step::SameClient { hwnd, client } => super::place::reframe::same_client(ctx.dll(), hwnd, client).map(|()| Vec::new())?,
            Step::Effect(effect) => {
                if effect.shows_top() {
                    ctx.mark(sake::win::companions::Deed::Show);
                }
                let (user, surfaces, env) = super::needs::surfaces(ctx);
                input::apply(user, surfaces, env, effect)?;
                Vec::new()
            }
            Step::Image(image) => return outgoing::picture(ctx, thread, image),
            Step::Quiet(hwnd) => {
                super::control::paint::quiet(ctx, hwnd)?;
                Vec::new()
            }
            Step::ShowAsync { hwnd, command } => {
                if let Some(reply) = show_later(ctx, thread, hwnd, command)? {
                    return Ok(reply);
                }
                Vec::new()
            }
            Step::Deferred(entry) => crate::defer::arrange(ctx, entry)?,
            Step::Postpone(commit) => {
                let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
                sequence.steps.push_back(Step::Commit(commit));
                Vec::new()
            }
            Step::Commit(commit) => {
                let changed = crate::defer::commit(ctx, commit)?;
                let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
                sequence.steps.push_back(changed);
                Vec::new()
            }
            Step::Succeed => {
                ctx.set_last_error(sake::win::error::WinError::SUCCESS)?;
                Vec::new()
            }
            Step::Error(error) => {
                ctx.set_last_error(error)?;
                Vec::new()
            }
        };
        let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
        for step in expanded.into_iter().rev() {
            sequence.steps.push_front(step);
        }
    }
}

/// 別のスレッド `receiver` のウィンドウへ段 `send` を送り、答えまで `thread` を止める。答えは [`returned`] が確かめる。
///
/// # 契約
/// - 拒む: 書き換えられた中身を読む段 (枠と大きさを決める段) と送り手へ答える段は、呼んだスレッドのウィンドウだけに送るので、内部の不変条件の違反。[`super::sent::send_step`] の拒むもの
/// - 後: 送った記録を残し、答えを待って止まる @test(sake::guests otherwin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 送った記録を残した後で止まる
fn send_across(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, receiver: ThreadId, send: Send) -> Result<Reply, End> {
    match send.check {
        Check::Nothing | Check::Succeed | Check::Erase(_) | Check::FramePainted(_) | Check::Expect(_) | Check::ParentHandles | Check::Answer | Check::ListText(..) | Check::Icon { .. } | Check::MenuInit(_) => {}
        Check::Requested(_) | Check::Batched(_) | Check::BatchCalc(_) | Check::Track(_) | Check::DefaultMinMax(_) | Check::CalcSize(_) | Check::Resize(_) | Check::Reply(_) | Check::Notify | Check::Control { .. } | Check::Colored { .. } | Check::Fill { .. } | Check::Measured(_) => {
            return Err(state("自分のウィンドウだけに送る段の宛先が別のスレッドのウィンドウ"));
        }
    }
    let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    // 引数の中身と DC は受け手が作って確かめる。
    sequence.sent = Some(Sent { check: send.check, fixed: None, lent: None });
    super::sent::send_step(ctx, API, receiver, send)
}

