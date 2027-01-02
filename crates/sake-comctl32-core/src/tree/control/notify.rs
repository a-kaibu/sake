//! 親への知らせ (NMTREEVIEWA ほか) を作り、手順を一つずつ進める。

use sake_geom::Point;
use sake_winapi::args::Hwnd;
use sake_winapi::step::Step;

use super::super::flow::{Action, Fold, Notice};
use super::super::wire::{self, Header, Item, MASK_CHILDREN, MASK_HANDLE, MASK_IMAGE, MASK_PARAM, MASK_SELECTED_IMAGE, MASK_STATE};
use super::super::{Declared, ItemId, Tree};
use super::{After, Call, Control, Facts, Forward, Message, Next, Running, Stepped, View, held, measured, messages};

/// 知らせの番号 (ANSI)。
mod code {
    pub const RETURN: u32 = 0xFFFF_FFFC;
    pub const SET_FOCUS: u32 = 0xFFFF_FFF9;
    pub const KILL_FOCUS: u32 = 0xFFFF_FFF8;
    pub const SEL_CHANGING: u32 = 0xFFFF_FE6F;
    pub const SEL_CHANGED: u32 = 0xFFFF_FE6E;
    pub const GET_DISPINFO: u32 = 0xFFFF_FE6D;
    pub const ITEM_EXPANDING: u32 = 0xFFFF_FE6B;
    pub const ITEM_EXPANDED: u32 = 0xFFFF_FE6A;
    pub const DELETE_ITEM: u32 = 0xFFFF_FE67;
    pub const KEY_DOWN: u32 = 0xFFFF_FE64;
    pub const BEGIN_DRAG: u32 = 0xFFFF_FE69;
    pub const BEGIN_RIGHT_DRAG: u32 = 0xFFFF_FE68;
}

const WM_SET_FOCUS: u32 = 0x0007;
/// TVC_UNKNOWN と TVC_BYKEYBOARD。
const BY_UNKNOWN: u32 = 0;
const WM_CHANGEUISTATE: u32 = 0x0127;
const CLEAR_HIDDEN_FOCUS: u32 = 0x0001_0002;
const BY_MOUSE: u32 = 1;
const BY_KEYBOARD: u32 = 2;
/// 焦点を受けて選ぶときの action。
const BY_FOCUS: u32 = 0x1000;
/// TVE_COLLAPSE と TVE_EXPAND。
const COLLAPSE: u32 = 1;
const EXPAND: u32 = 2;

/// 知らせの送り主。
pub(super) const fn header(hwnd: u32, facts: Facts, code: u32) -> Header {
    Header { from: hwnd, id: facts.id, code, word: facts.word }
}

/// 親へ `block` を知らせる。
pub(super) const fn tell(control: &Control, facts: Facts, block: Vec<u8>, next: Next) -> Stepped {
    Ok(Step::Ask(Call::Tell { parent: control.parent, id: facts.id, block }, next))
}

/// 焦点の出入り: 選びの無い木が焦点を受けたら一番上の項目を選んでから、NM_SETFOCUS か NM_KILLFOCUS を知らせて 0。
pub(super) fn focus(state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let control = held(state.trees, message.hwnd)?;
    control.search.clear();
    if message.message == WM_SET_FOCUS
        && control.tree.caret().is_none()
        && let Some(first) = control.tree.first_visible()
    {
        let flow = measured(control.tree.select(Some(first), Action::Focus))?;
        return advance(state, Running { hwnd: message.hwnd, flow, after: After::Focused(message) }, facts, 0);
    }
    focused(control, message, facts)
}

/// NM_SETFOCUS か NM_KILLFOCUS を知らせて 0。
fn focused(control: &Control, message: Message, facts: Facts) -> Stepped {
    let code = if message.message == WM_SET_FOCUS { code::SET_FOCUS } else { code::KILL_FOCUS };
    tell(control, facts, wire::plain_notice(header(message.hwnd.0, facts, code)), Next::Answer(message.hwnd, 0))
}

/// WM_KEYDOWN: TVN_KEYDOWN を知らせてから動く。
pub(super) fn key_down(control: &Control, message: Message, facts: Facts) -> Stepped {
    let [first, second, ..] = message.wparam.to_le_bytes();
    let key = u16::from_le_bytes([first, second]);
    tell(control, facts, wire::key_notice(header(message.hwnd.0, facts, code::KEY_DOWN), key), Next::Pressed(message, false))
}

/// キーの操作を親へ知らせて 0 を答える (WM_CHANGEUISTATE の UIS_CLEAR と UISF_HIDEFOCUS。guest/treemouse.golden の cues)。
pub(super) fn cue(state: View<'_>, hwnd: Hwnd) -> Stepped {
    let parent = held(state.trees, hwnd)?.parent;
    Ok(Step::Ask(cued(parent), Next::Answer(hwnd, 0)))
}

/// 親 `parent` への知らせ。
pub(super) const fn cued(parent: Hwnd) -> Call {
    Call::Send { to: Forward::Send, hwnd: parent, message: WM_CHANGEUISTATE, wparam: CLEAR_HIDDEN_FOCUS, lparam: 0 }
}

/// 知らせの項目の欄。`mask` の他の欄は 0。
fn described(tree: &Tree, item: Option<ItemId>, mask: u32) -> Item {
    let node = item.and_then(|item| tree.node(item));
    let filled = Item { mask, item: wire::handle(item), ..Item::default() };
    let Some(node) = node else {
        return filled;
    };
    let content = &node.content;
    let has = |bit: u32| mask & bit != 0;
    Item {
        state: if has(MASK_STATE) { node.state() } else { 0 },
        image: if has(MASK_IMAGE) { content.image.cast_unsigned() } else { 0 },
        selected_image: if has(MASK_SELECTED_IMAGE) { content.selected_image.cast_unsigned() } else { 0 },
        children: u32::from(has(MASK_CHILDREN)),
        param: if has(MASK_PARAM) { content.param } else { 0 },
        ..filled
    }
}

/// 展開の知らせの項目の欄 (子を申告した項目は cChildren も持つ)。
fn folding(tree: &Tree, item: ItemId) -> Item {
    let counted = tree.node(item).is_none_or(|node| node.content.children == Declared::Counted);
    let mask = MASK_HANDLE | MASK_STATE | MASK_PARAM | MASK_IMAGE | MASK_SELECTED_IMAGE | if counted { 0 } else { MASK_CHILDREN };
    described(tree, Some(item), mask)
}

/// 選びの知らせの項目の欄。
fn chosen(tree: &Tree, item: Option<ItemId>) -> Item {
    described(tree, item, MASK_HANDLE | MASK_STATE | MASK_PARAM)
}

/// 知らせ `notice` の構造体。
fn block(tree: &Tree, hwnd: u32, facts: Facts, notice: Notice) -> Vec<u8> {
    let at = |code| header(hwnd, facts, code);
    let fold = |fold| match fold {
        Fold::Collapse => COLLAPSE,
        Fold::Expand => EXPAND,
    };
    let by = |action| match action {
        Action::Message => BY_UNKNOWN,
        Action::Keyboard => BY_KEYBOARD,
        Action::Mouse => BY_MOUSE,
        Action::Focus => BY_FOCUS,
    };
    match notice {
        Notice::AskChildren(item) => {
            let asked = described(tree, Some(item), MASK_HANDLE | MASK_PARAM);
            wire::display_notice(at(code::GET_DISPINFO), Item { mask: MASK_CHILDREN, children: 0, ..asked })
        }
        Notice::Expanding(item, way) => wire::tree_notice(at(code::ITEM_EXPANDING), fold(way), None, Some(folding(tree, item))),
        Notice::Expanded(item, way) => wire::tree_notice(at(code::ITEM_EXPANDED), fold(way), None, Some(folding(tree, item))),
        Notice::Changing { new, action } => wire::tree_notice(at(code::SEL_CHANGING), by(action), Some(chosen(tree, tree.caret())), Some(chosen(tree, new))),
        Notice::Changed { old, action } => wire::tree_notice(at(code::SEL_CHANGED), by(action), Some(chosen(tree, old)), Some(chosen(tree, tree.caret()))),
        Notice::Deleting(item) => wire::tree_notice(at(code::DELETE_ITEM), 0, Some(described(tree, Some(item), MASK_HANDLE | MASK_PARAM)), None),
        Notice::Return => wire::plain_notice(at(code::RETURN)),
    }
}

/// マウスの知らせ (NM_CLICK など) を送る。
pub(super) fn clicked(control: &Control, message: Message, facts: Facts, code: u32, next: Next) -> Stepped {
    tell(control, facts, wire::plain_notice(header(message.hwnd.0, facts, code)), next)
}

/// 項目 `item` の引きずりの始まり (`right` は右のボタン) を知らせる。
pub(super) fn dragging(control: &Control, message: Message, facts: Facts, item: ItemId, right: bool, at: Point<i32>, next: Next) -> Stepped {
    let code = if right { code::BEGIN_RIGHT_DRAG } else { code::BEGIN_DRAG };
    let dragged = described(&control.tree, Some(item), MASK_HANDLE | MASK_STATE | MASK_PARAM);
    tell(control, facts, wire::drag_notice(header(message.hwnd.0, facts, code), dragged, at), next)
}

/// 直前の知らせの答え `reply` で手順を進める。知らせがあれば送り、終われば答える。
pub(super) fn advance(state: View<'_>, mut running: Running, facts: Facts, reply: u32) -> Stepped {
    let hwnd = running.hwnd;
    let control = held(state.trees, hwnd)?;
    if let Some(notice) = running.flow.advance(&mut control.tree, messages::area(facts), reply) {
        let block = block(&control.tree, hwnd.0, facts, notice);
        return tell(control, facts, block, Next::Told(Box::new(running)));
    }
    match running.after {
        After::Flow => messages::finish(control, hwnd, facts, running.flow.answer()),
        After::Value(value) => messages::finish(control, hwnd, facts, value),
        After::Focused(message) => focused(control, message, facts),
        After::Focus => messages::finish_focusing(control, hwnd, facts),
        After::Cued => messages::finish_cued(control, hwnd, facts),
    }
}
