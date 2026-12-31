//! マウスの押し (guest/treemouse.golden)。名前の上の押しと右の押しは、上げか引きずりを待ってから知らせる。

use sake_geom::Point;
use sake_winapi::step::{Halt, Step};

use super::super::flow::{Action, Fold};
use super::super::drag::dragged;
use super::super::metrics::hit;
use super::super::{Declared, EXPANDED};
use super::{After, Call, Facts, Forward, Message, Next, Replied, Running, Stepped, View, client, done, held, measured, notify, refused};
use super::press::{Press, RIGHT_DOWN, Stage};
use crate::cases::Comctl32Case;

const LEFT_DOWN: u32 = 0x0201;
const LEFT_DOUBLE: u32 = 0x0203;
const MOUSE_MOVE: u32 = 0x0200;
const MIDDLE_DOUBLE: u32 = 0x0209;
const MOUSE_LAST: u32 = 0x020E;
const QUIT: u32 = 0x0012;
const CONTEXT_MENU: u32 = 0x007B;
/// NM_CLICK・NM_DBLCLK・NM_RCLICK。
const CLICK: u32 = 0xFFFF_FFFE;
const DOUBLE_CLICK: u32 = 0xFFFF_FFFD;
const RIGHT_CLICK: u32 = 0xFFFF_FFFB;
/// TVS_DISABLEDRAGDROP。
const TVS_DISABLEDRAGDROP: u32 = 0x0010;

/// マウスの押しか、送りのメッセージか。
pub(super) const fn handles(message: u32) -> bool {
    matches!(message, LEFT_DOWN | LEFT_DOUBLE | RIGHT_DOWN)
}

/// 押しを受けた。右の押しとダブルクリックは先に焦点を移す。
pub(super) fn handle(state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let control = held(state.trees, message.hwnd)?;
    let tree = &control.tree;
    let found = tree.hit(Point::from_words(message.lparam), client(facts), |item| tree.text_width(item));
    let (item, flags) = match found {
        Some(found) => (found.item, found.flags),
        None => (None, 0),
    };
    let press = Press { message, stage: Stage::Focused, item, flags, down: None, fixed: facts.style & TVS_DISABLEDRAGDROP != 0 };
    // 右の押しは、待ちと知らせの間、押した項目を落とし先として示す (guest/treemouse.golden の drag.right の state)。
    if press.aimed() {
        control.tree.aim(press.item);
        control.stale = true;
    }
    begin(state, press, facts)
}

/// 上げを待つか、知らせる。
fn begin(state: View<'_>, press: Press, facts: Facts) -> Stepped {
    if press.waits() {
        return press.then(Stage::Captured, Call::Capture(press.hwnd()));
    }
    notice(state, press, facts)
}

/// 上げを待ち終えた後の知らせ。右の押しは先に焦点を移す。名前もボタンも指さないダブルクリックは焦点を移すだけ。
fn notice(state: View<'_>, mut press: Press, facts: Facts) -> Stepped {
    if press.double() && !press.labelled() && press.flags & hit::BUTTON == 0 {
        return press.then(Stage::Ended, Call::Focus(press.hwnd()));
    }
    if press.right() && !facts.focused {
        return press.then(Stage::Focused, Call::Focus(press.hwnd()));
    }
    let control = held(state.trees, press.hwnd())?;
    let code = if press.right() {
        RIGHT_CLICK
    } else if press.double() {
        DOUBLE_CLICK
    } else {
        CLICK
    };
    press.stage = Stage::Told;
    notify::clicked(control, press.message, facts, code, Next::Mouse(Box::new(press)))
}

/// 知らせに親が 0 を答えた後の動き。
fn act(state: View<'_>, press: Press, facts: Facts) -> Stepped {
    if press.right() {
        return press.then(Stage::Positioned, Call::MessagePos);
    }
    let hwnd = press.hwnd();
    let control = held(state.trees, hwnd)?;
    let tree = &control.tree;
    let parent = press.item.filter(|item| tree.node(*item).is_some_and(|node| !node.children().is_empty() || node.content.children != Declared::Counted));
    let toggled = parent.filter(|_| press.flags & hit::BUTTON != 0 || (press.double() && press.labelled()));
    let flow = if let Some(item) = toggled {
        let open = tree.node(item).is_some_and(|node| node.state() & EXPANDED != 0);
        Some(measured(tree.fold(item, if open { Fold::Collapse } else { Fold::Expand }, Action::Mouse))?)
    } else if let Some(item) = press.item.filter(|_| press.labelled() && !press.double()) {
        Some(measured(tree.select(Some(item), Action::Mouse))?)
    } else {
        None
    };
    match flow {
        Some(flow) => notify::advance(state, Running { hwnd, flow, after: After::Focus }, facts, 0),
        None => Ok(Step::Ask(Call::Focus(hwnd), Next::Answer(hwnd, 0))),
    }
}

/// `block` の `at` バイト目の語。
fn word(block: &[u8], at: usize) -> Option<u32> {
    block.get(at..).and_then(|rest| rest.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes))
}

/// 2 語の点。
fn pair(block: &[u8], at: usize) -> Option<Point<i32>> {
    Some(Point { x: word(block, at)?.cast_signed(), y: word(block, at.checked_add(4)?)?.cast_signed() })
}

/// 取り出した MSG の番号と、取り出した時のカーソルの点 (画面の座標)。
fn taken(block: &[u8]) -> Option<(u32, Point<i32>)> {
    Some((word(block, 4)?, pair(block, 20)?))
}

/// 押した点の画面の座標が届いたので、待ち始める。
fn located(mut press: Press, block: &[u8]) -> Stepped {
    let Some(down) = pair(block, 0) else {
        return refused(Comctl32Case::TreeMessage);
    };
    press.down = Some(down);
    press.then(Stage::Peeked, Call::Peek)
}
/// 続きを進める。
pub(super) fn resume(state: View<'_>, press: Press, reply: Replied) -> Stepped {
    match reply {
        Replied::Facts(Some(facts)) => arrived(state, press, facts),
        Replied::Told { result, block } => told(state, press, result, &block),
        Replied::Value(value) => returned(state, press, value),
        Replied::Facts(None) => refused(Comctl32Case::TreeWindow),
    }
}

/// 窓の様子が届いた。
fn arrived(state: View<'_>, press: Press, facts: Facts) -> Stepped {
    match press.stage {
        Stage::Refocused | Stage::Ready(false) => notice(state, press, facts),
        Stage::Ready(true) => begun(state, press, facts),
        Stage::Answered(0) => act(state, press, facts),
        Stage::Answered(_) => ended(state, press),
        Stage::Focused | Stage::Captured | Stage::Located | Stage::Peeked | Stage::Dispatched | Stage::Released(_) | Stage::Dragged | Stage::Told | Stage::Positioned | Stage::Ended => {
            refused(Comctl32Case::TreeMessage)
        }
    }
}

/// 入れ物を持つ呼び出し (PeekMessageW・ClientToScreen・DispatchMessageW・知らせ) が戻った。
fn told(state: View<'_>, press: Press, result: u32, block: &[u8]) -> Stepped {
    match press.stage {
        Stage::Peeked if result == 0 => press.then(Stage::Captured, Call::Wait),
        Stage::Peeked => peeked(press, block),
        Stage::Located => located(press, block),
        Stage::Told => {
            let hwnd = press.hwnd();
            press.then(Stage::Answered(result), Call::Facts(hwnd))
        }
        Stage::Focused | Stage::Refocused | Stage::Captured | Stage::Dispatched | Stage::Released(_) | Stage::Ready(_) | Stage::Dragged | Stage::Answered(_) | Stage::Positioned | Stage::Ended => {
            returned(state, press, result)
        }
    }
}

/// 入れ物の無い呼び出しか、戻り値を使わない呼び出しが戻った。
fn returned(state: View<'_>, press: Press, value: u32) -> Stepped {
    let hwnd = press.hwnd();
    match press.stage {
        Stage::Focused => press.then(Stage::Refocused, Call::Facts(hwnd)),
        Stage::Captured if press.down.is_none() => press.then(Stage::Located, Call::Screen { hwnd, at: Point::from_words(press.message.lparam) }),
        Stage::Captured | Stage::Dispatched => press.then(Stage::Peeked, Call::Peek),
        Stage::Released(dragged) => press.then(Stage::Ready(dragged), Call::Facts(hwnd)),
        Stage::Ended => done(0),
        Stage::Dragged => ended(state, press),
        Stage::Positioned => {
            unaim(state, press)?;
            let call = Call::Send { to: Forward::Default, hwnd, message: CONTEXT_MENU, wparam: hwnd.0, lparam: value };
            Ok(Step::Ask(call, Next::Answer(hwnd, 0)))
        }
        Stage::Refocused | Stage::Located | Stage::Peeked | Stage::Ready(_) | Stage::Told | Stage::Answered(_) => refused(Comctl32Case::TreeMessage),
    }
}

/// 落とし先を下ろして 0。
fn ended(state: View<'_>, press: Press) -> Stepped {
    unaim(state, press)?;
    done(0)
}

/// 右の押しで示した落とし先を下ろす。
fn unaim(state: View<'_>, press: Press) -> Result<(), Halt> {
    if press.aimed() {
        let control = held(state.trees, press.hwnd())?;
        control.tree.aim(None);
        control.stale = true;
    }
    Ok(())
}

/// 待ちの間に取り出したメッセージ: ボタンの上げ下げか、幅を超えた動きで待ちを終え、マウス以外は配る。
fn peeked(press: Press, block: &[u8]) -> Stepped {
    let Some((message, at)) = taken(block) else {
        return refused(Comctl32Case::TreeMessage);
    };
    match message {
        LEFT_DOWN..=MIDDLE_DOUBLE => press.then(Stage::Released(false), Call::Release),
        MOUSE_MOVE if press.labelled() && !press.fixed && press.down.is_some_and(|down| dragged(down, at)) => press.then(Stage::Released(true), Call::Release),
        MOUSE_MOVE..=MOUSE_LAST => press.then(Stage::Peeked, Call::Peek),
        QUIT => press.then(Stage::Released(false), Call::Quit(block.to_vec())),
        _ => press.then(Stage::Dispatched, Call::Dispatch(block.to_vec())),
    }
}

/// 引きずりの始まりを知らせる。
fn begun(state: View<'_>, mut press: Press, facts: Facts) -> Stepped {
    let control = held(state.trees, press.hwnd())?;
    let Some(item) = press.item else {
        return refused(Comctl32Case::TreeMissing);
    };
    press.stage = Stage::Dragged;
    notify::dragging(control, press.message, facts, item, press.right(), Point::from_words(press.message.lparam), Next::Mouse(Box::new(press)))
}
