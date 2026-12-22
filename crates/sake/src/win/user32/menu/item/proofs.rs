//! メニューの項目の種類・状態の語、整え方 (`settled`)、GetMenuState の答え (`state_word`)、壊すサブメニュー (`dropped`) の性質。Windows
//! 実機との照合は guest/menufields.c・menuchange.c・menusep.c の縦断試験。

use super::{Item, Kind, State, dropped, settled, state_word};

/// fType と fState の語は、MFT_* と MFS_* のビットだけを受けて、そのまま返す。AppendMenuA などの旗の状態は MF_DEFAULT を除く四つのビットだけ。
/// ビットを替えると、替えるビットは渡したもの、他は前のまま。任意の語。
#[kani::proof]
#[kani::unwind(1)]
fn menu_item_words() {
    let (word, mask, flags): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let kind = Kind::of(word);
    assert_eq!(kind.map(Kind::bits), if word & !0x6B64 == 0 { Some(word) } else { None });
    if let Some(kind) = kind {
        assert_eq!(kind.has(mask), word & mask != 0);
        assert_eq!(kind.with_radio().bits(), word | 0x200);
    }
    let state = State::of(word);
    assert_eq!(state.map(State::bits), if word & !0x108B == 0 { Some(word) } else { None });
    assert_eq!(State::flagged(word).bits(), word & 0x8B);
    if let Some(state) = state {
        assert_eq!(state.has(mask), word & mask != 0);
        let after = state.replaced(mask, flags);
        assert_eq!(after.bits() & !mask, word & !mask);
        assert_eq!(after.bits() & mask, flags & mask & 0x108B);
        assert!(State::of(after.bits()) == Some(after));
    }
}

/// 何も見せない項目は、区切りか持ち主が描くもののまま、他は区切りだけになる。区切りはいつも灰色で選べず、もう一度整えても変わらない。任意の種類と
/// 状態。
#[kani::proof]
#[kani::unwind(1)]
fn menu_items_settle() {
    let (Some(kind), Some(state)) = (Kind::of(kani::any()), State::of(kani::any())) else { return };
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
    let (Some(kind), Some(state)) = (Kind::of(kani::any()), State::of(kani::any())) else { return };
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
fn replaced_submenus() {
    let (before, after): (Option<u32>, Option<u32>) = (kani::any(), kani::any());
    match dropped(before, after) {
        Some(sub) => assert!(before == Some(sub) && after != Some(sub)),
        None => assert!(before.is_none() || before == after),
    }
}
