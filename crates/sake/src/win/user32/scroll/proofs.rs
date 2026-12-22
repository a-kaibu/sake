//! スクロールバーの範囲を置く規則の、任意の入れ物と大きさについての性質。

use super::{Bars, Range, Side, info_words, set_empty};

/// 任意の側。
fn any_side() -> Side {
    if kani::any() { Side::Horizontal } else { Side::Vertical }
}

/// 任意の範囲。
fn any_range() -> Range {
    match kani::any::<u8>() % 3 {
        0 => Range::Unset,
        1 => Range::Empty,
        _ => Range::EmptyPaged,
    }
}

/// `side` の範囲と、もう片方の範囲。
fn sides(bars: Bars, side: Side) -> (Range, Range) {
    match side {
        Side::Horizontal => (bars.horizontal, bars.vertical),
        Side::Vertical => (bars.vertical, bars.horizontal),
    }
}

/// スクロールの範囲: 空の範囲を片方に置くと、もう片方も空で残す求めが無ければ範囲の入れ物ごと無くなり、他は置いた側だけが変わる。
/// 任意の入れ物と大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_set_empty() {
    let old = if kani::any() { Some(Bars { horizontal: any_range(), vertical: any_range() }) } else { None };
    let side = any_side();
    let page: u32 = kani::any();
    let keep: bool = kani::any();
    let before = old.map_or(Range::Unset, |old| sides(old, side).1);
    match set_empty(old, side, page, keep) {
        None => assert!(!keep && before != Range::Unset),
        Some(after) => {
            assert!(keep || before == Range::Unset);
            assert_eq!(sides(after, side), (if page > 0 { Range::EmptyPaged } else { Range::Empty }, before));
        }
    }
}

/// SCROLLINFO に書く語: 置いた空の範囲は 0 から 0・1 以下の大きさ、置いていない側は 0 から 100・大きさ 0。位置は 0。任意の入れ物。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_info_words() {
    let bars = Bars { horizontal: any_range(), vertical: any_range() };
    let side = any_side();
    let [size, mask, min, max, page, pos, track] = info_words(bars, side);
    assert_eq!((size, mask, min, pos, track), (28, 0x17, 0, 0, 0));
    match sides(bars, side).0 {
        Range::Unset => assert_eq!((max, page), (100, 0)),
        Range::Empty => assert_eq!((max, page), (0, 0)),
        Range::EmptyPaged => assert_eq!((max, page), (0, 1)),
    }
}
