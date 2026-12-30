//! TVM_GETITEMA: 親に問う欄を TVN_GETDISPINFO で問い、TVITEMA を書く。

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::super::super::wire::{self, Item, MASK_CHILDREN, MASK_HANDLE, MASK_IMAGE, MASK_PARAM, MASK_SELECTED_IMAGE, MASK_STATE, MASK_TEXT};
use super::super::super::{Declared, Node, Text};
use super::super::{Facts, Message, Next, Stepped, View, done, held, messages, notify, refused, va};
use super::{TEXT_LIMIT, put, words};
use crate::cases::Comctl32Case;

/// 問い合わせる TVITEM。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Wanted {
    /// TVITEM の番地。
    at: u32,
    /// 親に問う欄の mask。
    asked: u32,
}

/// TVM_GETITEMA: 親に問う欄があれば知らせ、無ければ書く。
pub(super) fn get(mut state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let asked = Item::from_words(words::<10>(&mut state.guest, message.lparam)?);
    let control = held(state.trees, message.hwnd)?;
    let Some(node) = messages::item_of(asked.item).and_then(|item| control.tree.node(item)) else {
        return done(0);
    };
    let mut callback = 0;
    if asked.mask & MASK_TEXT != 0 && node.content.text == Text::Asked {
        callback |= MASK_TEXT;
    }
    if asked.mask & MASK_CHILDREN != 0 && node.content.children == Declared::Asked {
        callback |= MASK_CHILDREN;
    }
    if callback == 0 {
        fill(&mut state.guest, node, message.lparam, asked)?;
        return done(1);
    }
    let shown = Item { mask: callback, item: asked.item, text: asked.text, room: asked.room, param: node.content.param, ..Item::default() };
    let block = wire::display_notice(notify::header(message.hwnd.0, facts, 0xFFFF_FE6D), shown);
    notify::tell(control, facts, block, Next::Displayed(message, Box::new(Wanted { at: message.lparam, asked: callback })))
}

/// 名前を `asked` の入れ物へ、入る長さまで NUL で終えて書く。
fn copy_text(guest: &mut Guest<'_>, asked: Item, text: &[u8]) -> Result<(), Halt> {
    let Some(room) = asked.room.checked_sub(1) else {
        return Ok(());
    };
    let mut bytes: Vec<u8> = text.iter().copied().take(host_len(room)).collect();
    bytes.push(0);
    guest.write(va(asked.text), &bytes)
}

/// 持っている欄を書く。
fn fill(guest: &mut Guest<'_>, node: &Node, at: u32, asked: Item) -> Result<(), Halt> {
    let has = |bit: u32| asked.mask & bit != 0;
    let content = &node.content;
    let mut out = asked;
    if has(MASK_STATE) {
        out.state = node.state() & asked.state_mask;
    }
    if has(MASK_IMAGE) {
        out.image = content.image.cast_unsigned();
    }
    if has(MASK_SELECTED_IMAGE) {
        out.selected_image = content.selected_image.cast_unsigned();
    }
    if has(MASK_CHILDREN) {
        out.children = u32::from(!node.children().is_empty() || content.children == Declared::Yes);
    }
    if has(MASK_PARAM) {
        out.param = content.param;
    }
    if has(MASK_HANDLE) || has(MASK_PARAM) || has(MASK_STATE) || has(MASK_CHILDREN) || has(MASK_IMAGE) || has(MASK_SELECTED_IMAGE) || has(MASK_TEXT) {
        put(guest, at, &out.words())?;
    }
    if has(MASK_TEXT) && let Text::Held(text) = &content.text {
        copy_text(guest, asked, text)?;
    }
    Ok(())
}

/// TVN_GETDISPINFO が戻った: 親の答えた欄と持っている欄を書く。
pub(in super::super) fn displayed(mut state: View<'_>, message: Message, wanted: Wanted, block: &[u8]) -> Stepped {
    let control = held(state.trees, message.hwnd)?;
    let original = Item::from_words(words::<10>(&mut state.guest, wanted.at)?);
    let Some(answered) = block.get(12..).and_then(<[u8]>::first_chunk::<40>) else {
        return refused(Comctl32Case::TreeMessage);
    };
    let mut given = [0; 10];
    for (word, bytes) in given.iter_mut().zip(answered.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*bytes);
    }
    let given = Item::from_words(given);
    let Some(node) = messages::item_of(original.item).and_then(|item| control.tree.node(item)) else {
        return done(0);
    };
    let kept = Item { mask: original.mask & !wanted.asked, ..original };
    fill(&mut state.guest, node, wanted.at, kept)?;
    if wanted.asked & MASK_CHILDREN != 0 {
        put(&mut state.guest, wanted.at.wrapping_add(32), &[given.children])?;
    }
    if wanted.asked & MASK_TEXT != 0 {
        let Some(text) = state.guest.c_string(va(given.text), TEXT_LIMIT)? else {
            return refused(Comctl32Case::TreeItem);
        };
        copy_text(&mut state.guest, original, &text)?;
    }
    done(1)
}
