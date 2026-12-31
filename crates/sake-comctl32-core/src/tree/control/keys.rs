//! WM_KEYDOWN の後の動きと、WM_CHAR で打って探す。

use sake_num::{Absent, OrAbsent as _};

use super::super::flow::{Action, Flow};
use super::super::keys::Stroke;
use super::super::{ItemId, Text, Tree};
use sake_winapi::args::Hwnd;

use super::{After, Call, Facts, Halt, Message, Next, Running, Step, Stepped, Trees, View, done, held, measured, messages, notify, refused};
use crate::cases::Comctl32Case;

/// 続きの字とみなす、前の字からの時間の上限 (guest/treeview.golden の posted: 900 ミリ秒は続く。Sleep の 900 ミリ秒はこの幅の中)。
const KEPT: u32 = 920;
/// 打ち直しとみなす時間の下限 (同じく 1100 ミリ秒は打ち直し)。間の時間は測っていない。
const RESTARTS: u32 = 1100;

const VK_MENU: u32 = 0x12;

/// 後に続く WM_CHAR を一つ捨てるキー (VK_BACK・VK_MULTIPLY・VK_ADD・VK_SUBTRACT)。
const fn swallows(key: u32) -> bool {
    matches!(key, 0x08 | 0x6A | 0x6B | 0x6D)
}

/// TVN_KEYDOWN が戻った: 親が 0 でない値を返したら、続く WM_CHAR を一つ捨てる (guest/treemouse.golden の answered)。
pub(super) fn answered(state: View<'_>, message: Message, result: u32) -> Stepped {
    if result != 0 {
        swallow(state.trees, message.hwnd)?;
    }
    Ok(Step::Ask(Call::Facts(message.hwnd), Next::Pressed(message, result != 0)))
}

/// この後の WM_CHAR をもう一つ捨てる。
fn swallow(trees: &mut Trees, hwnd: Hwnd) -> Result<(), Halt> {
    let control = held(trees, hwnd)?;
    control.ignored = control.ignored.saturating_add(1);
    Ok(())
}

/// TVN_KEYDOWN の後: キーの動き。
pub(super) fn pressed(state: View<'_>, message: Message, swallowed: bool, facts: Facts) -> Stepped {
    let control = held(state.trees, message.hwnd)?;
    let held_control = facts.control;
    // 一つのキーで捨てる字は一つ。親の返した値でもう数えていれば足さない。
    if !swallowed && !held_control && swallows(message.wparam) {
        control.ignored = control.ignored.saturating_add(1);
    }
    let stroke = Stroke { key: message.wparam, control: held_control };
    let flow = measured(control.tree.key(stroke, messages::area(facts)))?;
    // Alt のキーは親へ知らせない (guest/treemouse.golden の cues)。
    let after = if message.wparam == VK_MENU { After::Value(0) } else { After::Cued };
    notify::advance(state, Running { hwnd: message.hwnd, flow, after }, facts, 0)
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

/// WM_CHAR。捨てる数が残っていれば一つ減らして 1、無ければ打った字を足して探して 0。
pub(super) fn typed(state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let control = held(state.trees, message.hwnd)?;
    if let Some(left) = control.ignored.checked_sub(1) {
        control.ignored = left;
        return done(1);
    }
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
    notify::advance(state, Running { hwnd: message.hwnd, flow, after: After::Cued }, facts, 0)
}

