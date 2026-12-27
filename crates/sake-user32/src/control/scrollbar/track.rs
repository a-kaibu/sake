//! 左ボタンで押している間の輪: 矢印と溝は押した形で知らせを送り、つまみは動かした位置を知らせる
//! (Windows 実機 guest/scrollmsg.golden)。

use kome::ThreadId;
use sake::end::End;
use sake::win::Reply;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_gdi32::Hgdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_geom::{Point, Rect};
use sake_user32_core::keys::VK_LBUTTON;
use sake_user32_core::listview::mouse::position;
use sake_user32_core::scrollctl::press::{END, Held, POSITION, Press, TRACKING, code, word};
use sake_user32_core::scrollctl::{Part, Shape, dragged, hit, pressed_arrow, pressed_page, resting_arrow, thumb};

use super::{bar, keep, ops, paint_steps};
use crate::message::{Filter, Message, Target as Wanting};
use crate::msg::Dispatcher;
use crate::retrieve::{How, Out, Retrieve};
use crate::seq::{self, Done, Send, Step, Words};
use crate::{Family, User, needs};

/// WM_HSCROLL。
const WM_HSCROLL: u32 = 0x0114;
/// WM_VSCROLL。
const WM_VSCROLL: u32 = 0x0115;
/// WM_MOUSEMOVE。
const WM_MOUSEMOVE: u32 = 0x0200;
/// WM_LBUTTONUP。
const WM_LBUTTONUP: u32 = 0x0202;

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
    let brush = Hgdi(needs::track_brush(ctx));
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
    let Some(part) = hit(shape, held.range, pt).filter(|_| !disabled) else { return Ok(Reply::Return(0)) };
    let thread = ctx.thread();
    let pos = held.range.pos;
    let grab = thumb(shape, held.range).map_or(0, |span| shape.along(pt).saturating_sub(span.from));
    let pressed = ctx.dll().queues.get(&thread).is_some_and(|queue| queue.keys.down(VK_LBUTTON));
    if part == Part::Thumb && !pressed {
        let mut steps = vec![tell(ctx.dll(), hwnd, shape.vertical, (TRACKING, pos))?, tell(ctx.dll(), hwnd, shape.vertical, (POSITION, pos))?];
        steps.extend(paint_steps(ctx, hwnd, false)?);
        steps.push(tell(ctx.dll(), hwnd, shape.vertical, (END, pos))?);
        return seq::run(ctx, thread, steps, Done::Value(0));
    }
    keep(ctx.dll_mut(), hwnd, Held { press: Some(Press { part, grab, track: pos, over: true }), ..held })?;
    ctx.dll_mut().desktop.capture = Some(hwnd);
    let mut steps = Vec::new();
    if part != Part::Thumb {
        redraw_part(ctx, hwnd, (shape, held), (part, true))?;
        steps.push(tell(ctx.dll(), hwnd, shape.vertical, (code(part), pos))?);
    }
    then_wait(ctx, thread, hwnd, steps)
}

/// 棒の WM_CANCELMODE: 押しを忘れて捕まえを離す。
///
/// # 契約
/// - 後: 押していれば押しを捨てて捕まえを外し、0 @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(super) fn cancel(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let (_, held) = bar(ctx.dll(), hwnd).ok_or(state("ScrollBar が無い"))?;
    if held.press.is_some() {
        keep(ctx.dll_mut(), hwnd, Held { press: None, ..held })?;
        ctx.dll_mut().desktop.capture = None;
    }
    Ok(Reply::Return(0))
}

/// 押している棒の、次のメッセージの取り出しへ進む。押していなければ 0。
///
/// # 契約
/// - 後: 押していれば取り出し、他は 0 @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn awaiting(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    if !bar(ctx.dll(), hwnd).is_some_and(|(_, held)| held.press.is_some()) {
        return Ok(Reply::Return(0));
    }
    let filter = Filter { target: Wanting::Any, range: None };
    crate::retrieve::retrieve_with(ctx, thread, Retrieve::new(Out::Press(hwnd), filter, How::Get))
}

/// ボタンが離れた: 押した形を戻し、知らせを終える。
fn release(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, (shape, held): (Shape, Held), press: Press) -> Result<Reply, End> {
    keep(ctx.dll_mut(), hwnd, Held { press: None, ..held })?;
    ctx.dll_mut().desktop.capture = None;
    let mut steps = Vec::new();
    if press.part == Part::Thumb {
        steps.push(tell(ctx.dll(), hwnd, shape.vertical, (POSITION, press.track))?);
        steps.extend(paint_steps(ctx, hwnd, false)?);
    } else if press.over {
        redraw_part(ctx, hwnd, (shape, held), (press.part, false))?;
    }
    steps.push(tell(ctx.dll(), hwnd, shape.vertical, (END, held.range.pos))?);
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 指す点が動いた: つまみは位置を変えて知らせ、矢印と溝は指す点が外なら押した形を戻す。
fn moved(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, (shape, held): (Shape, Held), (press, pt): (Press, Point<i32>)) -> Result<Reply, End> {
    if press.part == Part::Thumb {
        let track = dragged(shape, held.range, shape.along(pt).saturating_sub(press.grab));
        if track == press.track {
            return awaiting(ctx, thread, hwnd);
        }
        keep(ctx.dll_mut(), hwnd, Held { press: Some(Press { track, ..press }), ..held })?;
        let brush = needs::track_brush(ctx);
        let dc = super::super::paint::control_dc(ctx, hwnd, false)?;
        super::draw(ctx, hwnd, dc, brush)?;
        needs::discard_dc(ctx, dc);
        needs::present(ctx, hwnd);
        let steps = vec![tell(ctx.dll(), hwnd, shape.vertical, (TRACKING, track))?];
        return then_wait(ctx, thread, hwnd, steps);
    }
    let over = hit(shape, held.range, pt) == Some(press.part);
    if over != press.over {
        keep(ctx.dll_mut(), hwnd, Held { press: Some(Press { over, ..press }), ..held })?;
        redraw_part(ctx, hwnd, (shape, held), (press.part, over))?;
    }
    awaiting(ctx, thread, hwnd)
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
        _ => match crate::msg::dispatch(ctx, message, Dispatcher::Press(hwnd))? {
            Reply::Return(_) => awaiting(ctx, thread, hwnd),
            reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
        },
    }
}
