//! 左ボタンで押している間の輪: 矢印と溝は押した形で知らせを送り、つまみは動かした位置を知らせる
//! (Windows 実機 guest/scrollmsg.golden)。

use sake_user32_core::dispatching::WM_SYSTIMER;
use kome::{Instant, ThreadId};
use sake::end::End;
use sake::win::Reply;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake_gdi32::Hgdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_geom::{Point, Rect};
use sake_user32_core::keys::VK_LBUTTON;
use sake_user32_core::listview::mouse::position;
use sake_user32_core::scrollctl::press::{END, Held, POSITION, Press, TRACKING, code, first_repeat, next_repeat, word};
use sake_user32_core::scrollctl::{Part, Shape, dragged_to, grab, hit, pressed_arrow, pressed_page, resting_arrow};

use super::{bar, keep, ops, paint_steps};
use crate::message::{Filter, Message};
use crate::TickCount;
use crate::msg::Dispatcher;
use crate::seq::{self, Done, Send, Step, Words};
use crate::{Family, User, needs};

/// WM_HSCROLL。
use sake_user32_core::wm::WM_HSCROLL;
/// WM_VSCROLL。
use sake_user32_core::wm::WM_VSCROLL;
/// WM_MOUSEMOVE。
use sake_user32_core::wm::WM_MOUSEMOVE;
/// WM_LBUTTONUP。
use sake_user32_core::wm::WM_LBUTTONUP;
/// WS_TABSTOP。
const WS_TABSTOP: u32 = 0x0001_0000;
/// 繰り返しの WM_SYSTIMER の wParam。
const REPEAT_ID: u64 = 0xFFFE;

/// 親へ知らせる段。`pos` はつまみの位置。
fn tell(user: &User, hwnd: Hwnd, vertical: bool, (notice, pos): (u32, i32)) -> Result<Step, End> {
    let Some(Family::Child { parent, .. }) = user.window(hwnd.0).map(|window| window.family) else { return Err(state("子でない ScrollBar")) };
    let message = if vertical { WM_VSCROLL } else { WM_HSCROLL };
    Ok(Step::Send(Send::values(parent, Words { message, wparam: word(notice, pos), lparam: hwnd.0 })))
}

/// 棒の DC へ命令 `ops` を描いて画面へ見せる。
fn direct(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, commands: &[Op]) -> Result<(), End> {
    let dc = super::super::paint::control_dc(ctx, hwnd, false)?;
    needs::draw_look(ctx, dc, commands)?;
    needs::discard_dc(ctx, dc);
    needs::present(ctx, hwnd);
    Ok(())
}

/// 部分 `part` を押した形 (`down`) か、戻した形に描く。溝の反転は二度で元に戻る。
fn redraw_part(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (shape, held): (Shape, Held), (part, down): (Part, bool)) -> Result<(), End> {
    if let Some(Rect { left, top, right, bottom }) = pressed_page(shape, held.range, part) {
        return direct(ctx, hwnd, &[Op::Invert(Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) })]);
    }
    let fills = if down { pressed_arrow(shape, part) } else { resting_arrow(shape, part, false) };
    let brush = Hgdi(super::track_brush(ctx));
    direct(ctx, hwnd, &ops(fills, brush))
}

/// 引数 `lparam` の点。
fn point(lparam: u32) -> Point<i32> {
    let Point { x, y } = position(lparam);
    Point { x: i32::from(x), y: i32::from(y) }
}

/// 段 `steps` を行い、ボタンが離れるのを待つ。
fn then_wait(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, steps: Vec<Step>) -> Result<Reply, End> {
    seq::run(ctx, thread, steps, Done::Press(hwnd))
}

/// 棒の WM_LBUTTONDOWN: 押した部分の知らせを送り、捕まえて離れるのを待つ。
///
/// # 契約
/// - 後: 使えない棒と何も無い所は 0。つまみは、ボタンが押されていなければ動かさずに終える知らせだけを送る @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(super) fn down(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, lparam: u32) -> Result<Reply, End> {
    let (shape, held) = bar(ctx.dll(), hwnd).ok_or(state("ScrollBar が無い"))?;
    let disabled = ctx.dll().window(hwnd.0).is_some_and(|window| window.style & super::super::super::family::WS_DISABLED != 0);
    let pt = point(lparam);
    // 使えない棒の押しは、最後のエラーを ERROR_ACCESS_DENIED にする (guest/scrollmsg.golden の disabled)。
    if disabled {
        ctx.set_last_error(WinError::ACCESS_DENIED)?;
        return Ok(Reply::Return(0));
    }
    let Some(part) = hit(shape, held.range, pt) else { return Ok(Reply::Return(0)) };
    let thread = ctx.thread();
    let pos = held.range.pos;
    let grab = grab(shape, held.range, pt);
    // WS_TABSTOP の棒は、押すとフォーカスを得る (guest/scrollmsg.golden の up.plain)。
    let tab_stop = ctx.dll().window(hwnd.0).is_some_and(|window| window.style & WS_TABSTOP != 0);
    let mut steps: Vec<Step> = tab_stop.then_some(Step::Focus(hwnd)).into_iter().collect();
    let pressed = ctx.dll().queues.get(&thread).is_some_and(|queue| queue.keys.down(VK_LBUTTON));
    if part == Part::Thumb && !pressed {
        steps.extend([tell(ctx.dll(), hwnd, shape.vertical, (TRACKING, pos))?, tell(ctx.dll(), hwnd, shape.vertical, (POSITION, pos))?]);
        steps.extend(paint_steps(ctx, hwnd, false)?);
        steps.push(tell(ctx.dll(), hwnd, shape.vertical, (END, pos))?);
        return seq::run(ctx, thread, steps, Done::Value(0));
    }
    let due = first_repeat(ctx.now());
    keep(ctx.dll_mut(), hwnd, Held { press: Some(Press { part, real: pressed, grab, track: pos, over: true, at: pt, due }), ..held })?;
    ctx.dll_mut().desktop.capture = Some(hwnd);
    // 押している間はキャレットを隠す。フォーカスをこれから得る棒は WM_SETFOCUS で隠す。
    super::super::caret::hide(ctx, hwnd)?;
    if part != Part::Thumb {
        redraw_part(ctx, hwnd, (shape, held), (part, true))?;
        // 描く前にキャレットを隠そうとし、フォーカスを得ない棒は持たないので ERROR_ACCESS_DENIED が残る (guest/scrollmsg.golden の no_tab)。
        if !tab_stop && !super::super::caret::holds(ctx.dll(), thread, hwnd) {
            steps.push(Step::Error(WinError::ACCESS_DENIED));
        }
    }
    // つまみは掴んだ所の位置を、矢印と溝は押した部分を知らせる。
    steps.push(tell(ctx.dll(), hwnd, shape.vertical, (code(part), pos))?);
    then_wait(ctx, thread, hwnd, steps)
}

/// 棒の WM_CANCELMODE: 押しを忘れて捕まえを離す。
///
/// # 契約
/// - 後: 押していれば押しを捨てて捕まえを外し、最後のエラーを 0 にして 0 @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(super) fn cancel(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let (_, held) = bar(ctx.dll(), hwnd).ok_or(state("ScrollBar が無い"))?;
    if held.press.is_some() {
        end_press(ctx, hwnd, held)?;
    }
    // 使えなくする EnableWindow の前に届き、最後のエラーは 0 になる (guest/scrollmsg.golden の disable)。
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}

/// 押している棒の、次のメッセージの取り出しへ進む。押していなければ 0。
///
/// # 契約
/// - 後: 押していれば取り出し、他は 0 @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn awaiting(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    if bar(ctx.dll(), hwnd).is_none_or(|(_, held)| held.press.is_none()) {
        return Ok(Reply::Return(0));
    }
    crate::control::pressing::next(ctx, thread, hwnd)
}

/// 押しを終える: 押しを忘れて捕まえを離し、隠したキャレットを戻す。
fn end_press(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, held: Held) -> Result<(), End> {
    keep(ctx.dll_mut(), hwnd, Held { press: None, ..held })?;
    ctx.dll_mut().desktop.capture = None;
    super::super::caret::show(ctx, hwnd)?;
    Ok(())
}

/// ボタンが離れた: 押した形を戻し、知らせを終える。
fn release(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, (shape, held): (Shape, Held), press: Press) -> Result<Reply, End> {
    // 押した形を戻すのは、実際に押したボタンを離したときだけ。
    let left = if press.over { held.left.released(press.part, press.real) } else { held.left };
    end_press(ctx, hwnd, Held { left, ..held })?;
    let mut steps = Vec::new();
    if press.part == Part::Thumb {
        steps.push(tell(ctx.dll(), hwnd, shape.vertical, (POSITION, press.track))?);
        steps.extend(paint_steps(ctx, hwnd, false)?);
    } else if press.over && press.real {
        redraw_part(ctx, hwnd, (shape, held), (press.part, false))?;
    }
    steps.push(tell(ctx.dll(), hwnd, shape.vertical, (END, held.range.pos))?);
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 指す点が動いた: つまみは位置を変えて知らせ、矢印と溝は指す点が外なら押した形を戻す。
fn moved(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, (shape, held): (Shape, Held), (press, pt): (Press, Point<i32>)) -> Result<Reply, End> {
    let press = Press { at: pt, ..press };
    keep(ctx.dll_mut(), hwnd, Held { press: Some(press), ..held })?;
    if press.part == Part::Thumb {
        let track = dragged_to(shape, held.range, (pt, press.grab));
        if track == press.track {
            return awaiting(ctx, thread, hwnd);
        }
        keep(ctx.dll_mut(), hwnd, Held { press: Some(Press { track, ..press }), ..held })?;
        let mut steps = vec![tell(ctx.dll(), hwnd, shape.vertical, (TRACKING, track))?];
        steps.extend(paint_steps(ctx, hwnd, false)?);
        return then_wait(ctx, thread, hwnd, steps);
    }
    follow(ctx, hwnd, (shape, held), press)?;
    awaiting(ctx, thread, hwnd)
}

/// 指す点 (`press.at`) が押した部分の上かを覚え、変われば押した形を切り替える。上なら真。
fn follow(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (shape, held): (Shape, Held), press: Press) -> Result<bool, End> {
    let over = hit(shape, held.range, press.at) == Some(press.part);
    if over != press.over {
        keep(ctx.dll_mut(), hwnd, Held { press: Some(Press { over, ..press }), ..held })?;
        redraw_part(ctx, hwnd, (shape, held), (press.part, over))?;
    }
    Ok(over)
}

/// 繰り返しの時刻: 指す点が押した部分の上ならもう一度知らせる (つまみが追いつけば溝の繰り返しは止まる)。
fn repeat(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, (shape, held): (Shape, Held), press: Press) -> Result<Reply, End> {
    if !follow(ctx, hwnd, (shape, held), press)? {
        return awaiting(ctx, thread, hwnd);
    }
    let steps = vec![tell(ctx.dll(), hwnd, shape.vertical, (code(press.part), held.range.pos))?];
    then_wait(ctx, thread, hwnd, steps)
}

/// 押している間の棒 (捕まえているもの) の、`thread` の `filter` が選ぶ繰り返しの時刻。
///
/// # 契約
/// - 後: 矢印か溝を押していれば次の繰り返しの時刻、他は `None` @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn repeat_due(user: &User, thread: ThreadId, filter: Filter) -> Option<Instant> {
    let hwnd = Hwnd(user.desktop.capture?.0);
    let press = bar(user, hwnd)?.1.press.filter(|press| press.part != Part::Thumb)?;
    (user.window(hwnd.0)?.thread == thread && filter.accepts(hwnd, WM_SYSTIMER)).then_some(press.due)
}

/// 時刻の来た繰り返しの WM_SYSTIMER を取り出す。`remove` なら次の時刻へ進める。
///
/// # 契約
/// - 後: 時刻が来ていれば WM_SYSTIMER、他は `None` で何も変えない @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn take_repeat(user: &mut User, thread: ThreadId, filter: Filter, remove: bool, now: Instant) -> Option<Message> {
    repeat_due(user, thread, filter).filter(|due| *due <= now)?;
    let hwnd = Hwnd(user.desktop.capture?.0);
    let pt = user.desktop.cursor;
    if remove {
        let (_, held) = bar(user, hwnd)?;
        let press = held.press?;
        keep(user, hwnd, Held { press: Some(Press { due: next_repeat(now), ..press }), ..held }).ok()?;
    }
    Some(Message { hwnd: hwnd.0, message: WM_SYSTIMER, wparam: REPEAT_ID, lparam: 0, time: TickCount::at(now), pt })
}

/// 押している間に取り出した `message`。
///
/// # 契約
/// - 後: 左ボタンが離れれば終え、動けば追い、他は宛先へ配って待ち続ける @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, message: Message) -> Result<Reply, End> {
    let Some((shape, held)) = bar(ctx.dll(), hwnd) else { return Ok(Reply::Return(0)) };
    let Some(press) = held.press else { return Ok(Reply::Return(0)) };
    match message.message {
        WM_LBUTTONUP => release(ctx, thread, hwnd, (shape, held), press),
        WM_MOUSEMOVE => {
            let lparam = crate::message::words("ControlProc", message)?.lparam;
            moved(ctx, thread, hwnd, (shape, held), (press, point(lparam)))
        }
        WM_SYSTIMER if message.wparam == REPEAT_ID => repeat(ctx, thread, hwnd, (shape, held), press),
        _ => match crate::msg::dispatch(ctx, message, Dispatcher::Press(hwnd))? {
            Reply::Return(_) => awaiting(ctx, thread, hwnd),
            reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
        },
    }
}
