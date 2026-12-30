//! WM_KEYDOWN の後の動きと、WM_CHAR で打って探す。

use sake_num::{Absent, OrAbsent as _};

use super::super::flow::{Action, Flow};
use super::super::keys::Stroke;
use super::super::{ItemId, Text, Tree};
use super::{After, Facts, Message, Running, Stepped, View, done, held, measured, messages, notify, refused};
use crate::cases::Comctl32Case;

/// 続きの字とみなす、前の字からの時間の上限 (guest/treeview.golden の posted: 900 ミリ秒は続く。Sleep の 900 ミリ秒はこの幅の中)。
const KEPT: u32 = 920;
/// 打ち直しとみなす時間の下限 (同じく 1100 ミリ秒は打ち直し)。間の時間は測っていない。
const RESTARTS: u32 = 1100;

/// TVN_KEYDOWN の後: キーの動き。
pub(super) fn pressed(state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let control = held(state.trees, message.hwnd)?;
    let (shift, held_control) = facts.modifiers;
    let stroke = Stroke { key: message.wparam, shift, control: held_control };
    let flow = measured(control.tree.key(stroke, messages::area(facts)))?;
    notify::advance(state, Running { hwnd: message.hwnd, flow, after: After::Value(0) }, facts, 0)
}

impl super::Control {
    /// 打って探している文字列。
    pub(super) fn search(&self) -> &[u8] {
        &self.search
    }
}

/// 見える行で、名前が `typed` で始まる項目。一字目は選びの次から、続きは選びから探し、末尾の後は先頭へ回る。
fn found(tree: &Tree, typed: &[u8]) -> Option<ItemId> {
    let rows = tree.rows();
    let at = tree.caret().and_then(|caret| rows.iter().position(|row| *row == caret));
    let start = at.map(|at| at.saturating_add(usize::from(typed.len() == 1))).absent(Absent::Unset, 0);
    let start = start.min(rows.len());
    for step in 0..rows.len() {
        let at = start.saturating_add(step).checked_rem(rows.len())?;
        let row = *rows.get(at)?;
        if named(tree, row, typed) {
            return Some(row);
        }
    }
    None
}

/// 名前が `typed` で始まるか (ASCII の大文字と小文字は同じ)。
fn named(tree: &Tree, row: ItemId, typed: &[u8]) -> bool {
    let Some(node) = tree.node(row) else {
        return false;
    };
    match &node.content.text {
        Text::Held(text) => text.get(..typed.len()).is_some_and(|head| head.eq_ignore_ascii_case(typed)),
        Text::Asked => false,
    }
}

/// WM_CHAR。焦点が無ければ 1、あれば打った字を足して探して 0。
pub(super) fn typed(state: View<'_>, message: Message, facts: Facts) -> Stepped {
    if !facts.focused {
        return done(1);
    }
    let control = held(state.trees, message.hwnd)?;
    let Some(letter) = u8::try_from(message.wparam).ok().filter(|letter| *letter == b' ' || letter.is_ascii_graphic()) else {
        return refused(Comctl32Case::TreeKey);
    };
    if !control.search.is_empty() {
        match facts.time.wrapping_sub(control.typed) {
            0..=KEPT => {}
            RESTARTS.. => control.search.clear(),
            _ => return refused(Comctl32Case::TreeSearchPause),
        }
    }
    control.typed = facts.time;
    control.search.push(letter);
    let flow = match found(&control.tree, &control.search) {
        Some(item) => measured(control.tree.select(Some(item), Action::Keyboard))?,
        None => Flow::answered(0),
    };
    notify::advance(state, Running { hwnd: message.hwnd, flow, after: After::Value(0) }, facts, 0)
}

