//! 一覧のマウスのボタン: 押して離れるのを待つ輪と、その間の段 ([`super`])。

use kome::ThreadId;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_geom::Point;
use sake_save::Save;
use sake_user32_core::listview::keys::{Held, Listing};
use sake_user32_core::listview::label;
use sake_user32_core::listview::mouse::{self, Button, Clicked, Focusing};
use sake_user32_core::listview::scroll::Width;
use sake_user32_core::listview::{self as model, Change, Plan};

use super::{API, LVN_ITEMACTIVATE, Act, Note, height_of, hit_item, notify, state_of, step_of, then, viewed, NONE, WM_CAPTURECHANGED, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_MOUSEMOVE, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP};
use crate::User;
use crate::cases::User32Case;
use crate::inherited::Inherited;
use crate::input::{WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP};
use crate::message::{Filter, Message, Target as Wanting};
use crate::msg::Dispatcher;
use crate::retrieve::{How, Out, Retrieve};
use crate::seq::{self, Check, Done, Send, Step, Words};

const NM_CLICK: u32 = 0xFFFF_FFFE;
const NM_DBLCLK: u32 = 0xFFFF_FFFD;
const NM_RCLICK: u32 = 0xFFFF_FFFB;
const NM_RDBLCLK: u32 = 0xFFFF_FFFA;
const NM_RELEASEDCAPTURE: u32 = 0xFFFF_FFF0;
const VK_ESCAPE: u32 = 0x1B;
/// 他のボタンのメッセージの終わり (WM_MOUSEWHEEL の手前)。
const WM_MBUTTONDBLCLK: u32 = 0x0209;

/// ボタンが離れるのを待つ一覧。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Pressing {
    /// 押した所の画面の座標。
    #[save(2)]
    x: i32,
    /// 押した所の画面の座標。
    #[save(3)]
    y: i32,
    /// 離れた後の段。
    #[save(4)]
    rest: Vec<Step>,
}

/// 押されたボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mouse {
    /// クライアントの座標。
    #[save(1)]
    x: i16,
    /// クライアントの座標。
    #[save(2)]
    y: i16,
    /// 右のボタンか。
    #[save(3)]
    right: bool,
    /// ダブルクリックか。
    #[save(4)]
    double: bool,
    /// Shift と Ctrl。
    #[save(5)]
    held: Held,
}

/// ボタンの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Press {
    /// マウスを捕まえて放し、WM_CAPTURECHANGED と NM_RELEASEDCAPTURE を送る。
    #[save(1)]
    Grab(#[save(1)] Mouse),
    /// 押した所の手順を行う。
    #[save(2)]
    Click(#[save(1)] Mouse),
    /// ボタンが離れるまで捕まえる。
    #[save(3)]
    Capture,
    /// 捕まえを放して WM_CAPTURECHANGED を送る。
    #[save(4)]
    Uncapture,
    /// フォーカスを取る。
    #[save(5)]
    TakeFocus,
    /// フォーカスが `item` に残っていれば、その選びを外す。
    #[save(6)]
    Settle(#[save(1)] u32),
    /// NM_RCLICK の答えを受けた。0 なら WM_CONTEXTMENU を自分へ送る。
    #[save(7)]
    Context {
        /// 画面の座標。
        #[save(1)]
        x: i32,
        /// 画面の座標。
        #[save(2)]
        y: i32,
    },
}

/// ボタンの段 `step` を行い、続きの段を返す。`answer` は前に送った知らせの答え。
pub(super) fn act(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, step: Press, answer: u32) -> Result<Vec<Step>, End> {
    Ok(match step {
        Press::Grab(mouse) => {
            ctx.dll_mut().desktop.capture = Some(hwnd);
            let (user, _, env) = ctx.parts();
            crate::input::capture::release(user, env, hwnd)?;
            let list = state_of(ctx.dll_mut(), hwnd)?;
            vec![uncaptured(hwnd), notify(list, hwnd, Note::Plain(NM_RELEASEDCAPTURE), Check::Nothing), then(hwnd, Act::Press(Press::Click(mouse)))]
        }
        Press::Click(mouse) => clicked(ctx, hwnd, mouse)?,
        Press::Capture => {
            ctx.dll_mut().desktop.capture = Some(hwnd);
            Vec::new()
        }
        Press::Uncapture => {
            let (user, _, env) = ctx.parts();
            crate::input::capture::release(user, env, hwnd)?;
            vec![uncaptured(hwnd)]
        }
        Press::TakeFocus => take_focus(ctx, hwnd)?,
        Press::Settle(item) => {
            if state_of(ctx.dll_mut(), hwnd)?.row(item).is_some_and(|row| row.state & model::FOCUSED != 0) {
                vec![then(hwnd, Act::Start { plan: Plan { target: Change { item, mask: model::SELECTED, bits: 0 }, release: None }, counts: false })]
            } else {
                Vec::new()
            }
        }
        Press::Context { x, y } => {
            if answer == 0 {
                let packed = crate::input::point_lparam(Point { x, y });
                vec![Step::Send(Send::values(hwnd, Words { message: WM_CONTEXTMENU, wparam: hwnd.0, lparam: packed }))]
            } else {
                Vec::new()
            }
        }
    })
}

/// 捕まえを失った一覧へ送る WM_CAPTURECHANGED。
const fn uncaptured(hwnd: Hwnd) -> Step {
    Step::Send(Send::values(hwnd, Words { message: WM_CAPTURECHANGED, wparam: 0, lparam: 0 }))
}

/// ボタンを押すメッセージ: 押した所の手順を行い、要るなら離れるのを待つ。
pub(super) fn button_down(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, (wparam, lparam): (u32, u32)) -> Result<Reply, End> {
    if state_of(ctx.dll_mut(), hwnd)?.pressing.is_some() {
        return Err(unsupported(API, User32Case::UnmeasuredControlMessage));
    }
    let at = mouse::position(lparam);
    let mouse = Mouse {
        x: at.x,
        y: at.y,
        right: matches!(message, WM_RBUTTONDOWN | WM_RBUTTONDBLCLK),
        double: matches!(message, WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK),
        held: mouse::keys_held(wparam),
    };
    let thread = ctx.thread();
    seq::run(ctx, thread, vec![then(hwnd, Act::Press(Press::Grab(mouse)))], Done::Press(hwnd))
}

/// 押した所の手順と、離れた後の段。
fn clicked(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, mouse: Mouse) -> Result<Vec<Step>, End> {
    let Mouse { x: at_x, y: at_y, right, double, held } = mouse;
    let (x, y) = (i32::from(at_x), i32::from(at_y));
    let refused = || unsupported(API, User32Case::ListItemForm);
    let item = hit_item(ctx, hwnd, (x, y))?;
    let thread = ctx.at().thread;
    let focused = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()) == Some(hwnd);
    let height = height_of(ctx.dll(), hwnd)?;
    let corner = ctx.dll().window(hwnd.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client();
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let view = viewed(list, height);
    // 下の端で一部だけ見える行を押したときに先頭の行が動くかは測っていない。
    if item.is_some_and(|at| mouse::partly_seen(at, view)) {
        return Err(refused());
    }
    let states = list.states();
    let button = if right { Button::Right } else { Button::Left };
    let found = mouse::click(Listing { states: &states, mark: list.mark, single: list.single, view }, Clicked { item, button, double, held, focused }).ok_or_else(refused)?;
    list.mark = found.mark;
    let (index, subitem) = if let Some(index) = item {
        (index, 0)
    } else {
        let mut widths = Vec::new();
        for column in &list.columns {
            widths.push(Width(column.width));
        }
        (NONE, i16::try_from(label::missed(x, &widths).ok_or_else(refused)?).map_err(|_| refused())?)
    };
    let flags = mouse::key_flags(held);
    let mut tail = Vec::new();
    for phase in found.after {
        tail.push(step_of(hwnd, phase));
    }
    if let Some(old) = found.settle {
        tail.push(then(hwnd, Act::Press(Press::Settle(old))));
    }
    if found.focus == Focusing::After {
        tail.push(then(hwnd, Act::Press(Press::TakeFocus)));
    }
    let screen = mouse::on_screen(Point { x: corner.left, y: corner.top }, Point { x: at_x, y: at_y });
    if found.tells {
        let code = match (right, double) {
            (false, false) => NM_CLICK,
            (false, true) => NM_DBLCLK,
            (true, false) => NM_RCLICK,
            (true, true) => NM_RDBLCLK,
        };
        let note = Note::Clicked { code, item: index, subitem, x: at_x, y: at_y, flags };
        let menu = right && !double;
        tail.push(notify(list, hwnd, note, if menu { Check::Answer } else { Check::Nothing }));
        if menu {
            tail.push(then(hwnd, Act::Press(Press::Context { x: screen.x, y: screen.y })));
        }
        if double && !right && item.is_some() {
            tail.push(notify(list, hwnd, Note::Clicked { code: LVN_ITEMACTIVATE, item: index, subitem, x: at_x, y: at_y, flags }, Check::Nothing));
        }
    }
    let mut steps = Vec::new();
    if found.focus == Focusing::Before {
        steps.push(then(hwnd, Act::Press(Press::TakeFocus)));
    }
    for phase in found.before {
        steps.push(step_of(hwnd, phase));
    }
    if found.waits {
        list.pressing = Some(Pressing { x: screen.x, y: screen.y, rest: tail });
        steps.push(then(hwnd, Act::Press(Press::Capture)));
    } else {
        steps.append(&mut tail);
    }
    Ok(steps)
}

/// SetFocus(一覧) の段。活性でない隠れたウィンドウの中の一覧は、先にそのウィンドウを活性にする。
fn take_focus(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let thread = ctx.at().thread;
    if ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()) == Some(hwnd) {
        return Ok(Vec::new());
    }
    let (top, disabled) = crate::family::ascend(ctx.dll(), hwnd, |_, window| window.style & crate::family::WS_DISABLED != 0);
    if disabled {
        return Err(unsupported(API, User32Case::FocusDisabled));
    }
    let mut steps = if ctx.dll().desktop.activation.active() == Some(top) { Vec::new() } else { crate::input::focus::activation(ctx, top, None)? };
    steps.push(Step::Focus(hwnd));
    Ok(steps)
}

/// ボタンが離れるのを待つ一覧の、取り出しへ進む。待つものが無ければ 0。
///
/// # 契約
/// - 拒む: 取り出しの拒むもの
/// - 後: 待つ押し方があれば取り出し、無ければ 0 を返す @test(sake::guests listclick::the_default_host_matches_windows)
pub(crate) fn awaiting(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let waits = matches!(ctx.dll().inherited.get(&hwnd), Some(Inherited::List(list)) if list.pressing.is_some());
    if !waits {
        return Ok(Reply::Return(0));
    }
    let filter = Filter { target: Wanting::Any, range: None };
    crate::retrieve::retrieve_with(ctx, thread, Retrieve::new(Out::Press(hwnd), filter, How::Get))
}

/// ボタンが離れるのを待つ間に取り出した `message`。
///
/// # 契約
/// - 拒む: 捕まえを失う、押した所からの移動 (ドラッグ)、他のボタン、Esc
/// - 後: 左か右のボタンが離れれば捕まえを放して残りの段を行い 0、他は宛先へ配って待ち続ける @test(sake::guests listclick::the_default_host_matches_windows)
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, message: Message) -> Result<Reply, End> {
    if !matches!(ctx.dll().inherited.get(&hwnd), Some(Inherited::List(list)) if list.pressing.is_some()) {
        return Ok(Reply::Return(0));
    }
    if ctx.dll().desktop.capture != Some(hwnd) {
        return Err(unsupported(API, User32Case::UnmeasuredControlMessage));
    }
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let Some(pressing) = list.pressing.as_ref() else {
        return Ok(Reply::Return(0));
    };
    // 待つボタンでなくても、離れたメッセージで輪は終わり、そのメッセージは配らない。
    if message.hwnd == hwnd.0 && matches!(message.message, WM_LBUTTONUP | WM_RBUTTONUP) {
        let Some(mut pressing) = list.pressing.take() else {
            return Ok(Reply::Return(0));
        };
        let mut steps = vec![then(hwnd, Act::Press(Press::Uncapture))];
        steps.append(&mut pressing.rest);
        return seq::run(ctx, thread, steps, Done::Value(0));
    }
    let moved = message.message == WM_MOUSEMOVE && (message.pt.x, message.pt.y) != (pressing.x, pressing.y);
    let pressed = (WM_LBUTTONDOWN..=WM_MBUTTONDBLCLK).contains(&message.message);
    let escaped = message.message == WM_KEYDOWN && message.wparam == VK_ESCAPE;
    if moved || pressed || escaped {
        return Err(unsupported(API, User32Case::UnmeasuredControlMessage));
    }
    if message.message == WM_MOUSEMOVE {
        return awaiting(ctx, thread, hwnd);
    }
    match crate::msg::dispatch(ctx, message, Dispatcher::Press(hwnd))? {
        Reply::Return(_) => awaiting(ctx, thread, hwnd),
        reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
    }
}
