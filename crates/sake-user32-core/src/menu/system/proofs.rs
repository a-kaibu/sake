//! システムメニューの項目の性質。

/// システムメニューの項目: 0 は灰色で選べない区切り、SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE だけが Windows の絵の
/// ついた項目、他は印の無い番号の項目。任意の番号。
#[kani::proof]
#[kani::unwind(5)]
fn user_system_menu_items() {
    use super::system_item;
    use crate::menu::item::{Item, ItemState, Kind};
    let id: u32 = kani::any();
    let picture = matches!(id, 0xF120 | 0xF020 | 0xF030 | 0xF060);
    let item = system_item(id);
    let (kind, state) = if id == 0 { (Kind::SEPARATOR, ItemState::flagged(3)) } else { (Kind::default(), ItemState::default()) };
    assert_eq!(item, Item { id, kind, state, picture, ..Item::default() });
}
