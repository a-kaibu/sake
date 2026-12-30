//! マウスの押し (guest/treemouse.golden)。名前の上の押しと右の押しは、上げか引きずりを待ってから知らせる。

use sake_geom::Point;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Halt, Step};

use super::super::flow::{Action, Fold};
use super::super::metrics::{dragged, hit};
use super::super::scroll::Scroll;
use super::super::{Declared, EXPANDED, ItemId};
use super::messages::finish;
use super::{After, Call, Facts, Forward, Message, Next, Replied, Running, Stepped, View, client, done, held, measured, notify, refused};
use crate::cases::Comctl32Case;

const LEFT_DOWN: u32 = 0x0201;
const LEFT_DOUBLE: u32 = 0x0203;
const RIGHT_DOWN: u32 = 0x0204;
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

/// 押しの扱いの、次に答えを待つ所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// SetFocus が戻った。
    Focused,
    /// 焦点を移した後の窓の様子が届いた。
    Refocused,
    /// SetCapture か WaitMessage が戻った。
    Captured,
    /// 押した点を画面の座標にした。
    Located,
    /// PeekMessageW が戻った。
    Peeked,
    /// 待ちの間に届いたマウス以外のメッセージを配った (PostQuitMessage なら投函し直した)。
    Dispatched,
    /// ReleaseCapture が戻った。真は引きずり。
    Released(bool),
    /// 待ち終えた後の窓の様子が届いた。
    Ready(bool),
    /// 引きずりの知らせが戻った。
    Dragged,
    /// 押しの知らせが戻った。
    Told,
    /// 様子が届いた。値は知らせの戻り値。
    Answered(u32),
    /// GetMessagePos が戻った。
    Positioned,
    /// 焦点を移し終えたら 0。
    Ended,
}

/// 押しの扱いの途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Press {
    message: Message,
    stage: Stage,
    /// 押した所の項目と TVHT_*。
    item: Option<ItemId>,
    flags: u32,
    /// 押した点の画面の座標。
    down: Option<Point<i32>>,
    /// TVS_DISABLEDRAGDROP。
    fixed: bool,
}

impl Press {
    /// 押しを受けた窓。
    ///
    /// # 契約
    /// - 後: 窓 @test(sake::guests treemouse::the_default_host_matches_windows)
    #[must_use]
    pub const fn hwnd(&self) -> Hwnd {
        self.message.hwnd
    }

    const fn right(&self) -> bool {
        self.message.message == RIGHT_DOWN
    }

    const fn double(&self) -> bool {
        self.message.message == LEFT_DOUBLE
    }

    const fn labelled(&self) -> bool {
        self.flags & hit::LABEL != 0
    }

    /// 右の押しは、ボタンでない項目の行なら、その項目を落とし先にする。
    const fn aimed(&self) -> bool {
        self.right() && self.item.is_some() && self.flags & hit::BUTTON == 0
    }

    /// 上げか引きずりを待つ押しか: 右の押しと、名前の上の左の押し。
    const fn waits(&self) -> bool {
        self.right() || (!self.double() && self.labelled() && !self.fixed)
    }

    fn then(mut self, stage: Stage, call: Call) -> Stepped {
        self.stage = stage;
        Ok(Step::Ask(call, Next::Mouse(Box::new(self))))
    }
}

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
/// WM_VSCROLL。答えは 0。
pub(super) fn scrolled(state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let control = held(state.trees, message.hwnd)?;
    let [code, _, low, high] = message.wparam.to_le_bytes();
    let request = match code {
        0 => Scroll::LineUp,
        1 => Scroll::LineDown,
        2 => Scroll::PageUp,
        3 => Scroll::PageDown,
        4 | 5 => Scroll::To(u16::from_le_bytes([low, high])),
        6 => Scroll::First,
        7 => Scroll::Last,
        8 => return done(0),
        _ => return refused(Comctl32Case::TreeMessage),
    };
    control.stale |= control.tree.scroll(request, client(facts));
    finish(control, message.hwnd, facts, 0)
}

/// WM_MOUSEWHEEL。答えは 1。
pub(super) fn wheeled(state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let [_, _, low, high] = message.wparam.to_le_bytes();
    let lines = state.trees.wheel.turn(i16::from_le_bytes([low, high]));
    let control = held(state.trees, message.hwnd)?;
    control.stale |= control.tree.scroll(Scroll::Lines(lines), client(facts));
    finish(control, message.hwnd, facts, 1)
}

/// 続きを進める。
pub(super) fn resume(state: View<'_>, press: Press, reply: Replied) -> Stepped {
    let hwnd = press.hwnd();
    match (press.stage, reply) {
        (Stage::Focused, _) => press.then(Stage::Refocused, Call::Facts(hwnd)),
        (Stage::Refocused | Stage::Ready(false), Replied::Facts(Some(facts))) => notice(state, press, facts),
        (Stage::Captured, _) if press.down.is_none() => press.then(Stage::Located, Call::Screen { hwnd, at: Point::from_words(press.message.lparam) }),
        (Stage::Captured | Stage::Dispatched, _) => press.then(Stage::Peeked, Call::Peek),
        (Stage::Located, Replied::Told { block, .. }) => located(press, &block),
        (Stage::Peeked, Replied::Told { result: 0, .. }) => press.then(Stage::Captured, Call::Wait),
        (Stage::Peeked, Replied::Told { block, .. }) => peeked(press, block),
        (Stage::Ended, _) => done(0),
        (Stage::Released(dragged), _) => press.then(Stage::Ready(dragged), Call::Facts(hwnd)),
        (Stage::Ready(true), Replied::Facts(Some(facts))) => begun(state, press, facts),
        (Stage::Told, Replied::Told { result, .. }) => press.then(Stage::Answered(result), Call::Facts(hwnd)),
        (Stage::Answered(0), Replied::Facts(Some(facts))) => act(state, press, facts),
        (Stage::Dragged, _) | (Stage::Answered(_), Replied::Facts(Some(_))) => {
            unaim(state, press)?;
            done(0)
        }
        (Stage::Positioned, Replied::Value(position)) => {
            unaim(state, press)?;
            let call = Call::Send { to: Forward::Default, hwnd, message: CONTEXT_MENU, wparam: hwnd.0, lparam: position };
            Ok(Step::Ask(call, Next::Answer(hwnd, 0)))
        }
        _ => refused(Comctl32Case::TreeMessage),
    }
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
fn peeked(press: Press, block: Vec<u8>) -> Stepped {
    let Some((message, at)) = taken(&block) else {
        return refused(Comctl32Case::TreeMessage);
    };
    match message {
        LEFT_DOWN..=MIDDLE_DOUBLE => press.then(Stage::Released(false), Call::Release),
        MOUSE_MOVE if press.labelled() && !press.fixed && press.down.is_some_and(|down| dragged(down, at)) => press.then(Stage::Released(true), Call::Release),
        MOUSE_MOVE..=MOUSE_LAST => press.then(Stage::Peeked, Call::Peek),
        QUIT => press.then(Stage::Released(false), Call::Quit(block)),
        _ => press.then(Stage::Dispatched, Call::Dispatch(block)),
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
