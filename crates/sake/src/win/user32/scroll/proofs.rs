//! スクロールバーの範囲を置く規則の、任意の入れ物と大きさについての性質。

use super::{Emptied, Side, info_words, set_empty};

/// 任意の側。
fn any_side() -> Side {
    if kani::any() { Side::Horizontal } else { Side::Vertical }
}

/// スクロールの範囲: 空の範囲を片方に置くと、もう片方も空なら範囲の入れ物ごと無くなり、他は置いた側と 0 でない大きさかを覚える。
/// 任意の入れ物と大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_set_empty() {
    let old = if kani::any() { Some(Emptied { side: any_side(), paged: kani::any() }) } else { None };
    let side = any_side();
    let page: u32 = kani::any();
    let other_empty = matches!(old, Some(old) if old.side != side);
    match set_empty(old, side, page) {
        None => assert!(other_empty),
        Some(after) => {
            assert!(!other_empty);
            assert_eq!(after, Emptied { side, paged: page > 0 });
        }
    }
}

/// SCROLLINFO に書く語: 置いた空の範囲は 0 から 0・1 以下の大きさ、もう片方は 0 から 100・大きさ 0。位置は 0。任意の入れ物。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_info_words() {
    let page: u32 = kani::any();
    let side = any_side();
    let asked = any_side();
    if let Some(scroll) = set_empty(None, side, page) {
        let [size, mask, min, max, shown, pos, track] = info_words(scroll, asked);
        assert_eq!((size, mask, min, pos, track), (28, 0x17, 0, 0, 0));
        if asked == side {
            assert_eq!((max, shown), (0, page.min(1)));
        } else {
            assert_eq!((max, shown), (100, 0));
        }
    } else {
        assert!(false);
    }
}
