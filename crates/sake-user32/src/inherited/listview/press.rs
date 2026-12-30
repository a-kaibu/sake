//! 一覧のマウスのボタン: 押して離れるのを待つ輪と、その間の段 ([`super`])。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_geom::Point;
use sake_user32_core::listview::act::{Act, Mouse, Press};
use super::act::steps;
use sake_user32_core::listview::mouse;
use sake_user32_core::listview::press::{self, Spot};
use sake_user32_core::listview::{self as model, Change, Plan};

use super::{API, Note, view::height_of, view::hit_item, notify, state::state_of, then, WM_CAPTURECHANGED, WM_CONTEXTMENU};
use crate::User;
use crate::cases::User32Case;
use crate::seq::{self, Check, Done, Send, Step, Words};

const NM_RELEASEDCAPTURE: u32 = 0xFFFF_FFF0;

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
    let list = state_of(ctx.dll_mut(), hwnd)?;
    press::pressable(press::List { edit_labels: list.edit_labels, waiting: list.pressing.is_some() }).map_err(|case| unsupported(API, case))?;
    let at = mouse::position(lparam);
    let pushed = press::pushed(message);
    let mouse = Mouse {
        x: at.x,
        y: at.y,
        right: pushed.right,
        double: pushed.double,
        held: mouse::keys_held(wparam),
    };
    let thread = ctx.thread();
    seq::run(ctx, thread, vec![then(hwnd, Act::Press(Press::Grab(mouse)))], Done::Press(hwnd))
}

/// 押した所の手順と、離れた後の段。
fn clicked(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, mouse: Mouse) -> Result<Vec<Step>, End> {
    let item = hit_item(ctx, hwnd, (i32::from(mouse.x), i32::from(mouse.y)))?;
    let thread = ctx.at().thread;
    let focused = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()) == Some(hwnd);
    let height = height_of(ctx.dll(), hwnd)?;
    let corner = ctx.dll().window(hwnd.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client();
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let spot = Spot { item, focused, height, corner: Point { x: corner.left, y: corner.top } };
    let todos = press::clicked(list, spot, mouse).map_err(|case| unsupported(API, case))?;
    Ok(steps(list, hwnd, todos))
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
    let mut steps = if ctx.dll().desktop.activation.active() == Some(top) { Vec::new() } else { crate::input::focus::activation(ctx, top, (None, crate::input::focus::Behind::OtherApp))? };
    steps.push(Step::Focus(hwnd));
    Ok(steps)
}
