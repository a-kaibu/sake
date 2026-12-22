//! MENUITEMINFO の欄の旗・種類・状態の受け方と、dwTypeData の読み分けの性質。Windows 実機との照合は guest/menuquery.c・menuchange.c の縦断試験。

use super::{Info, Typed, typed, usable, words};
use crate::win::user32::menu::item::{Kind, Marks, ItemState};

/// 欄の旗は下の 9 ビットだけで、MIIM_TYPE は MIIM_STRING・MIIM_BITMAP・MIIM_FTYPE と一緒に使えない。種類と状態は頼まれた欄だけを確かめ、
/// 頼まれない欄は空と読む。dwTypeData は、ビットマップの種類なら絵、区切りか持ち主が描くものなら読まず、他は名前。任意の語。
#[kani::proof]
#[kani::unwind(1)]
fn user_insert_menu_item_shape() {
    let (mask, kind, state): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    assert_eq!(usable(mask), mask <= 0x1FF && !(mask & 0x10 != 0 && mask & 0x1C0 != 0));
    let info = Info { mask, kind, state, id: 0, sub: 0, marks: Marks::default(), data: 0, text: 0, length: 0, bitmap: None };
    let asked_kind = if mask & 0x110 != 0 { kind } else { 0 };
    let asked_state = if mask & 1 != 0 { state } else { 0 };
    assert_eq!(words(info), Kind::of(asked_kind).and_then(|kind| ItemState::of(asked_state).map(|state| (kind, state))));
    if let Some(kind) = Kind::of(kind) {
        let want = if kind.bits() & 4 != 0 { Typed::Bitmap } else if kind.bits() & 0x900 != 0 { Typed::Nothing } else { Typed::Name };
        assert_eq!(typed(kind), want);
    }
}
