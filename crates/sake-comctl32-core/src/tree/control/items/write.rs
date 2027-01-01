//! TVM_SETITEMA: 項目の画像と lParam を替える (guest/treeimage.golden)。名前・状態・子の印の替え方は測っていない。

use sake_winapi::step::Step;
use sake_winapi::word::Word;

use super::super::super::wire::{MASK_HANDLE, MASK_IMAGE, MASK_PARAM, MASK_SELECTED_IMAGE};
use super::super::{Message, Next, Stepped, View, done, held, messages, refused};
use super::{item_at, picture_number};
use crate::cases::Comctl32Case;

/// TVM_SETITEMA。
pub(super) fn set(mut state: View<'_>, message: Message, word: Word) -> Stepped {
    let (item, _) = item_at(&mut state.guest, message.lparam, word)?;
    if item.mask & !(MASK_HANDLE | MASK_IMAGE | MASK_SELECTED_IMAGE | MASK_PARAM) != 0 {
        return refused(Comctl32Case::TreeItem);
    }
    let control = held(state.trees, message.hwnd)?;
    let Some(content) = messages::item_of(item.item).and_then(|found| control.tree.content_mut(found)) else {
        return done(0);
    };
    let has = |bit: u32| item.mask & bit != 0;
    let mut image = content.image;
    let mut selected = content.selected_image;
    if has(MASK_IMAGE) {
        let Some(number) = picture_number(item.image.cast_signed()) else {
            return refused(Comctl32Case::TreeItem);
        };
        image = number;
    }
    if has(MASK_SELECTED_IMAGE) {
        let Some(number) = picture_number(item.selected_image.cast_signed()) else {
            return refused(Comctl32Case::TreeItem);
        };
        selected = number;
    }
    content.image = image;
    content.selected_image = selected;
    if has(MASK_PARAM) {
        content.param = item.param;
    }
    Ok(Step::Ask(super::super::Call::Facts(message.hwnd), Next::Refit(message.hwnd, 1)))
}
