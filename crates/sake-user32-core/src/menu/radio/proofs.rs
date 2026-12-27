//! 丸の印を付け直した後の種類と状態の性質。Windows 実機との照合は guest/menuradio.c の縦断試験。

use super::marked;
use crate::menu::item::{ItemState, Kind};

/// 選んだ項目だけに印があり、種類の丸の印は付くだけで外れない。印の他の状態と、丸の印の他の種類は変わらない。任意の種類と状態。
#[kani::proof]
#[kani::unwind(1)]
fn menu_radio_marks() {
    let (Some(kind), Some(state)) = (Kind::of(kani::any()), ItemState::of(kani::any())) else { return };
    let chosen: bool = kani::any();
    let (after_kind, after_state) = marked(kind, state, chosen);
    assert_eq!(after_state.has(8), chosen);
    assert_eq!(after_state.bits() & !8, state.bits() & !8);
    assert_eq!(after_kind.bits(), if chosen { kind.bits() | 0x200 } else { kind.bits() });
}
