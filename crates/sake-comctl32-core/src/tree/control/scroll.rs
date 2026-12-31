//! WM_VSCROLL と WM_MOUSEWHEEL (guest/treemouse.golden の tall と scrolls)。

use super::super::scroll::Scroll;
use super::messages::finish;
use super::{Facts, Message, Stepped, View, client, done, held, refused};
use crate::cases::Comctl32Case;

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
