//! 項目の列だけで決まること: 旗の組み立て、隣の項目、文字の一致、行の輪。

#[cfg(test)]
mod tests;

use super::{HILITE, Hand, Item, MOUSESELECT, POPUP, Pick, SYSMENU, Slot};

/// 次か前か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Next,
    Previous,
}

/// 行がシステムメニューを持つか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SystemItem {
    Present,
    Absent,
}

/// メニューの行の輪: システムメニュー、項目の順。
#[derive(Clone, Copy)]
pub(super) struct Ring<'a> {
    pub(super) items: &'a [Item],
    pub(super) system: SystemItem,
}

/// WM_MENUSELECT の wParam。
pub(super) const fn select_param(item: &Item, position: u32, extra: u32) -> u32 {
    let (low, popup) = match item.pick {
        Pick::Command(id) => (id, 0),
        Pick::Popup(_) => (position, POPUP),
        Pick::Separator => (position, 0),
    };
    ((item.state | HILITE | popup | extra) << 16) | (low & 0xFFFF)
}

/// 指し方の旗。
pub(super) const fn hand_flag(hand: Hand) -> u32 {
    match hand {
        Hand::Mouse => MOUSESELECT,
        Hand::Keys => 0,
    }
}

/// システムメニューの旗。
pub(super) const fn system_flag(system: bool) -> u32 {
    if system { SYSMENU } else { 0 }
}

/// 位置の項目。
pub(super) fn item_at(items: &[Item], position: u32) -> Option<Item> {
    match usize::try_from(position) {
        Ok(index) => items.get(index).copied(),
        Err(std::num::TryFromIntError { .. }) => None,
    }
}

/// 区切りを飛ばして、`from` の次か前の項目。`from` が無ければ端から。
pub(super) fn neighbour(items: &[Item], from: Option<u32>, way: Way) -> Option<u32> {
    let Ok(count) = u32::try_from(items.len()) else {
        return None;
    };
    let mut at = from;
    for _ in 0..count {
        let next = match (at, way) {
            (Some(position), Way::Next) => position.checked_add(1).filter(|next| *next < count),
            (Some(position), Way::Previous) => position.checked_sub(1),
            (None, Way::Next | Way::Previous) => None,
        };
        // 端の先は反対の端。
        let position = match next {
            Some(position) => position,
            None => match way {
                Way::Next => 0,
                Way::Previous => count.checked_sub(1)?,
            },
        };
        if item_at(items, position).is_some_and(|item| item.pick != Pick::Separator) {
            return Some(position);
        }
        at = Some(position);
    }
    None
}

/// `&` の付いた文字が `character` の項目と、その位置。
pub(super) fn matching(items: &[Item], character: u16) -> Vec<(u32, Item)> {
    let wanted = match u8::try_from(character) {
        Ok(byte) => u16::from(byte.to_ascii_uppercase()),
        Err(_) => character,
    };
    let mut found = Vec::new();
    let mut position = 0u32;
    for item in items {
        if item.mnemonic == Some(wanted) {
            found.push((position, *item));
        }
        position = position.saturating_add(1);
    }
    found
}

/// 行の場所の隣。項目の無い行には隣が無い。
pub(super) fn beside(at: Slot, ring: Ring<'_>, way: Way) -> Option<Slot> {
    let Ok(count) = u32::try_from(ring.items.len()) else {
        return None;
    };
    let last = count.checked_sub(1)?;
    let edge = match (ring.system, way) {
        (SystemItem::Present, Way::Next | Way::Previous) => Slot::System,
        (SystemItem::Absent, Way::Next) => Slot::Item(0),
        (SystemItem::Absent, Way::Previous) => Slot::Item(last),
    };
    Some(match (at, way) {
        (Slot::System, Way::Next) => Slot::Item(0),
        (Slot::System, Way::Previous) => Slot::Item(last),
        (Slot::Item(position), Way::Next) => match position.checked_add(1) {
            Some(next) if next < count => Slot::Item(next),
            Some(_) | None => edge,
        },
        (Slot::Item(position), Way::Previous) => match position.checked_sub(1) {
            Some(previous) => Slot::Item(previous),
            None => edge,
        },
    })
}
