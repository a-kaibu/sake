//! メニューの項目の種類・状態の語、整え方 (`settled`)、GetMenuState の答え (`state_word`)、壊すサブメニュー (`dropped`) の性質。Windows
//! 実機との照合は guest/menufields.c・menuchange.c・menusep.c の縦断試験。

use super::{Fields, Item, Kind, Label, Marks, ItemState, dropped, settled, state_word};

/// fType と fState の語は、MFT_* と MFS_* のビットだけを受けて、そのまま返す。AppendMenuA などの旗の状態は MF_DEFAULT を除く四つのビットだけ。
/// ビットを替えると、替えるビットは渡したもの、他は前のまま。任意の語。
#[kani::proof]
#[kani::unwind(1)]
fn append_menu_kinds() {
    let (word, mask, flags): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let kind = Kind::of(word);
    assert_eq!(kind.map(Kind::bits), if word & !0x6B64 == 0 { Some(word) } else { None });
    if let Some(kind) = kind {
        assert_eq!(kind.has(mask), word & mask != 0);
        assert_eq!(kind.with_radio().bits(), word | 0x200);
    }
    let state = ItemState::of(word);
    assert_eq!(state.map(ItemState::bits), if word & !0x108B == 0 { Some(word) } else { None });
    assert_eq!(ItemState::flagged(word).bits(), word & 0x8B);
    if let Some(state) = state {
        assert_eq!(state.has(mask), word & mask != 0);
        let after = state.replaced(super::Mask(mask), flags);
        assert_eq!(after.bits() & !mask, word & !mask);
        assert_eq!(after.bits() & mask, flags & mask & 0x108B);
        assert!(ItemState::of(after.bits()) == Some(after));
    }
}

/// 何も見せない項目は、区切りか持ち主が描くもののまま、他は区切りだけになる。区切りはいつも灰色で選べず、もう一度整えても変わらない。任意の種類と
/// 状態。
#[kani::proof]
#[kani::unwind(1)]
fn null_names_become_separators() {
    let (Some(kind), Some(state)) = (Kind::of(kani::any()), ItemState::of(kani::any())) else { return };
    let shown: bool = kani::any();
    let after = settled(kind, state, shown);
    assert_eq!(after.0, if shown || kind.has(0x900) { kind } else { Kind::SEPARATOR });
    assert_eq!(after.1.bits(), if after.0.has(0x800) { state.bits() | 3 } else { state.bits() });
    assert_eq!(settled(after.0, after.1, shown), after);
}

/// GetMenuState の答えは種類と状態の和 (名前の無いビットマップの項目は 4 も、システムメニューの絵の項目は 0x20000000 も)。サブメニューの項目は
/// 下位の 8 ビットに MF_POPUP と、8 ビット左へずらした 255 までの項目の数を足し、256 以上の項目は答えない。
#[kani::proof]
#[kani::unwind(1)]
fn menu_item_state_bits() {
    let (Some(kind), Some(state)) = (Kind::of(kani::any()), ItemState::of(kani::any())) else { return };
    let (bitmap, picture, sub, count): (u32, bool, Option<u32>, usize) = (kani::any(), kani::any(), kani::any(), kani::any());
    let word = kind.bits() | state.bits() | if bitmap != 0 { 4 } else { 0 };
    let want = match sub {
        None => Some(word),
        Some(_) if count <= 0xFF => Some(word & 0xFF | 0x10 | (count as u32) << 8),
        Some(_) => None,
    };
    assert_eq!(state_word(kind, state, bitmap != 0, sub.map(|_| count)), want);
    let item = Item { sub, kind, state, bitmap, picture, ..Item::default() };
    assert_eq!(item.state_answer(count), want.map(|word| word | u32::from(picture) << 29));
}

/// 壊すのは、替えたか外した前のサブメニューだけ。残るサブメニューは壊さない。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn modified_menu_targets() {
    let (before, after): (Option<u32>, Option<u32>) = (kani::any(), kani::any());
    match dropped(before, after) {
        Some(sub) => assert!(before == Some(sub) && after != Some(sub)),
        None => assert!(before.is_none() || before == after),
    }
}

/// 任意の項目 (名前は無いか空の並び)。
fn any_item() -> Option<Item> {
    let (kind, state) = (Kind::of(kani::any())?, ItemState::of(kani::any())?);
    let text = kani::any::<bool>().then(Vec::new);
    let marks = Marks { checked: kani::any(), unchecked: kani::any() };
    Some(Item { id: kani::any(), sub: kani::any(), kind, state, text, bitmap: kani::any(), marks, data: kani::any(), picture: kani::any(), measured: kani::any() })
}

/// サブメニューだけを書き換えると、番号は残り、0 なら外れ、他はつながる。返すのは [`dropped`] のもの。GetMenuItemID の答えは、つないだ項目なら
/// 0xFFFFFFFF、外した項目なら残った番号。任意の項目とハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn linked_menu_targets() {
    let Some(mut item) = any_item() else { return };
    let (id, before, sub): (u32, Option<u32>, u32) = (item.id, item.sub, kani::any());
    let gone = item.apply(Fields { sub: Some(sub), ..Fields::default() });
    let linked = if sub == 0 { None } else { Some(sub) };
    assert_eq!((item.id, item.sub), (id, linked));
    assert_eq!(gone, dropped(before, linked));
    assert_eq!(item.number(), if sub == 0 { id } else { u32::MAX });
}

/// 名前とビットマップの他の欄だけを書き換えると、渡した欄はその値、渡さない欄は前のまま。種類と状態は、その後で [`settled`] に整える。任意の項目と欄。
#[kani::proof]
#[kani::unwind(1)]
fn menu_info_changes() {
    let Some(mut item) = any_item() else { return };
    let before = (item.id, item.kind, item.state, item.marks, item.data, item.bitmap, item.text.is_some(), item.picture);
    let marks = kani::any::<bool>().then(|| Marks { checked: kani::any(), unchecked: kani::any() });
    let fields = Fields { id: kani::any(), kind: Kind::of(kani::any()), state: ItemState::of(kani::any()), marks, data: kani::any(), ..Fields::default() };
    let (id, kind, state, data) = (fields.id, fields.kind, fields.state, fields.data);
    assert!(item.apply(fields).is_none());
    assert_eq!((item.id, item.marks, item.data), (id.unwrap_or(before.0), marks.unwrap_or(before.3), data.unwrap_or(before.4)));
    assert_eq!((item.bitmap, item.text.is_some(), item.picture, item.measured), (before.5, before.6, before.7, false));
    let shown = before.6 || before.5 != 0;
    assert!((item.kind, item.state) == settled(kind.unwrap_or(before.1), state.unwrap_or(before.2), shown));
}

/// 名前かビットマップを書き換えた項目は、どちらかがあれば種類のまま、どちらも無ければ区切りになる (持ち主が描くものを除く)。番号・データ・印の絵・サブメニューは前のまま。
/// 任意の項目。
#[kani::proof]
#[kani::unwind(1)]
fn menu_info_items() {
    let Some(mut item) = any_item() else { return };
    let before = (item.id, item.sub, item.kind, item.state, item.marks, item.data, item.bitmap, item.text.is_some());
    let (named, bitmap): (Option<bool>, Option<u32>) = (kani::any(), kani::any());
    let text = named.map(|named| if named { Label::Units(Vec::new()) } else { Label::Null });
    assert!(item.apply(Fields { text, bitmap, ..Fields::default() }).is_none());
    let shown = named.unwrap_or(before.7) || bitmap.unwrap_or(before.6) != 0;
    assert_eq!((item.text.is_some(), item.bitmap), (named.unwrap_or(before.7), bitmap.unwrap_or(before.6)));
    assert!((item.kind, item.state) == settled(before.2, before.3, shown));
    assert_eq!((item.id, item.sub, item.marks, item.data), (before.0, before.1, before.4, before.5));
}

/// 全ての欄を渡した新しい項目は、渡した番号・サブメニュー・印の絵・データを持ち、種類と状態は [`settled`] のもの。Windows の絵は付かず、計っていない。
#[kani::proof]
#[kani::unwind(1)]
fn user_full_menu_item_shape() {
    let (Some(kind), Some(state)) = (Kind::of(kani::any()), ItemState::of(kani::any())) else { return };
    let (id, sub, bitmap, data): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let marks = Marks { checked: kani::any(), unchecked: kani::any() };
    let named: bool = kani::any();
    let text = Some(if named { Label::Units(Vec::new()) } else { Label::Null });
    let item = Item::new(Fields { id: Some(id), sub: Some(sub), kind: Some(kind), state: Some(state), text, bitmap: Some(bitmap), marks: Some(marks), data: Some(data) });
    assert_eq!((item.id, item.sub.unwrap_or(0), item.bitmap, item.data), (id, sub, bitmap, data));
    assert!(item.marks == marks && item.text.is_some() == named && !item.picture && !item.measured);
    assert!((item.kind, item.state) == settled(kind, state, named || bitmap != 0));
}
