//! 丸の印を付け直した後の種類と状態 (`radio_marked`) の性質。Windows 実機との照合は guest/menuradio.c の縦断試験。

use super::{MARK_SIZE, radio_marked};
use crate::win::user32::menu::item::{Kind, ItemState};

/// 選んだ項目だけに印があり、種類の丸の印は付くだけで外れない。印の他の状態と、丸の印の他の種類は変わらない。任意の種類と状態。
#[kani::proof]
#[kani::unwind(1)]
fn menu_radio_marks() {
    let (Some(kind), Some(state)) = (Kind::of(kani::any()), ItemState::of(kani::any())) else { return };
    let chosen: bool = kani::any();
    let (after_kind, after_state) = radio_marked(kind, state, chosen);
    assert_eq!(after_state.has(8), chosen);
    assert_eq!(after_state.bits() & !8, state.bits() & !8);
    assert_eq!(after_kind.bits(), if chosen { kind.bits() | 0x200 } else { kind.bits() });
}

/// 印の絵の大きさの答えは、下位の語が幅の 15、上位の語が高さの 15。
#[kani::proof]
#[kani::unwind(1)]
fn user_menu_mark_size() {
    assert_eq!((MARK_SIZE & 0xFFFF, MARK_SIZE >> 16), (15, 15));
}
