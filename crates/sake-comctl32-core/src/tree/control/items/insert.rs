//! TVM_INSERTITEMA: TVINSERTSTRUCTA を読み、名前の幅を測ってから項目を足す。

use sake_save::Save;
use sake_winapi::step::Step;
use sake_winapi::word::Word;

use super::super::super::flow::Flow;
use super::super::super::wire::{MASK_CHILDREN, MASK_IMAGE, MASK_PARAM, MASK_SELECTED_IMAGE, MASK_STATE, MASK_TEXT, TEXT_CALLBACK};
use super::super::super::{After as Spot, Content, ItemId, Text};
use super::super::{After, Call, Message, Next, Running, Stepped, View, held, messages, refused, va};
use super::{ROOT, FIRST, LAST, SORTED, PADDING, TEXT_LIMIT, item_at, picture_number, words};
use crate::cases::Comctl32Case;

/// 足しかけの項目。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pending {
    /// 親。
    parent: Option<ItemId>,
    /// 兄弟の中の位置 (TVI_* か兄弟の番号)。
    after: u32,
    /// 中身 (幅は未定)。
    content: Content,
}

/// TVM_INSERTITEMA: TVINSERTSTRUCTA を読み、名前の幅を測る。
pub(super) fn read_insert(mut state: View<'_>, message: Message, word: Word) -> Stepped {
    let size = word.size();
    let [parent] = words::<1>(&mut state.guest, message.lparam)?;
    let [after] = words::<1>(&mut state.guest, message.lparam.wrapping_add(size))?;
    let (item, _) = item_at(&mut state.guest, message.lparam.wrapping_add(size).wrapping_add(size), word)?;
    let control = held(state.trees, message.hwnd)?;
    let parent = if parent == 0 || parent == ROOT { None } else { Some(ItemId(parent)) };
    let has = |bit: u32| item.mask & bit != 0;
    if has(MASK_STATE) && item.state & item.state_mask != 0 {
        return refused(Comctl32Case::TreeItem);
    }
    let text = if !has(MASK_TEXT) {
        Text::Held(Vec::new())
    } else if item.text == TEXT_CALLBACK {
        Text::Asked
    } else {
        match state.guest.c_string(va(item.text), TEXT_LIMIT)? {
            Some(text) => Text::Held(text),
            None => return refused(Comctl32Case::TreeItem),
        }
    };
    let image = if has(MASK_IMAGE) { item.image.cast_signed() } else { 0 };
    let selected_image = if has(MASK_SELECTED_IMAGE) { item.selected_image.cast_signed() } else { 0 };
    let Some(children) = messages::declared(if has(MASK_CHILDREN) { item.children } else { 0 }) else {
        return refused(Comctl32Case::TreeItem);
    };
    if picture_number(image).is_none() || picture_number(selected_image).is_none() {
        return refused(Comctl32Case::TreeItem);
    }
    let param = if has(MASK_PARAM) { item.param } else { 0 };
    let content = Content { text, image, selected_image, children, param, width: 0 };
    let pending = Box::new(Pending { parent, after, content });
    let measuring = match &pending.content.text {
        Text::Held(text) => text.clone(),
        Text::Asked => Vec::new(),
    };
    Ok(Step::Ask(Call::Measure { font: control.font, text: measuring }, Next::Measured(message, pending)))
}

/// 名前の幅 `width` が分かった項目を足す。
pub(in super::super) fn insert(state: View<'_>, message: Message, pending: Pending, width: u32) -> Stepped {
    let control = held(state.trees, message.hwnd)?;
    control.stale = true;
    let Pending { parent, after, mut content } = pending;
    let spot = match after {
        FIRST => Spot::First,
        LAST | 0 => Spot::Last,
        SORTED => Spot::Sorted,
        sibling => Spot::Item(ItemId(sibling)),
    };
    content.width = match content.text {
        Text::Held(_) => width.cast_signed().saturating_add(PADDING),
        Text::Asked => 0,
    };
    let item = match control.tree.insert(parent, spot, content) {
        Ok(item) => item,
        Err(crate::tree::Refusal::NoItem | crate::tree::Refusal::NotSibling) => return refused(Comctl32Case::TreeMissing),
        Err(crate::tree::Refusal::UnmeasuredOrder) => return refused(Comctl32Case::TreeOrder),
        Err(crate::tree::Refusal::Exhausted) => return refused(Comctl32Case::TreeItem),
    };
    Ok(Step::Ask(Call::Facts(message.hwnd), Next::Resumed(Box::new(Running { hwnd: message.hwnd, flow: Flow::answered(item.0), after: After::Flow }), 0)))
}

