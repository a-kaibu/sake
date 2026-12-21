//! スクロールバーの範囲を置く規則の、任意の範囲と大きさについての性質。

use super::{Bar, Bars, Side, info_words, set_empty};

/// スクロールの範囲: 中身の無い範囲を片方に置くと、もう片方も空なら範囲の入れ物ごと無くなる。置いた側の大きさは 1 以下。
/// 任意の範囲と大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_set_empty() {
    let any = || Bar { min: kani::any(), max: kani::any(), page: kani::any(), pos: kani::any() };
    let old = if kani::any() { Some(Bars { horizontal: any(), vertical: any() }) } else { None };
    let side = if kani::any() { Side::Horizontal } else { Side::Vertical };
    let page: u32 = kani::any();
    let other = |bars: Bars| match side {
        Side::Horizontal => bars.vertical,
        Side::Vertical => bars.horizontal,
    };
    let kept = old.map_or(Bar { min: 0, max: 100, page: 0, pos: 0 }, other);
    match set_empty(old, side, page) {
        None => assert!(kept.min == 0 && kept.max == 0),
        Some(bars) => {
            assert_eq!(other(bars), kept);
            assert!(kept.min != 0 || kept.max != 0);
            let set = match side {
                Side::Horizontal => bars.horizontal,
                Side::Vertical => bars.vertical,
            };
            assert_eq!(set, Bar { min: 0, max: 0, page: if page == 0 { 0 } else { 1 }, pos: 0 });
        }
    }
}

/// SCROLLINFO に書く語は求めた側の範囲だけから決まり、置いた空の範囲は 0・0・1 以下の大きさ・位置 0 と読める。任意の範囲。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_info_words() {
    let any = || Bar { min: kani::any(), max: kani::any(), page: kani::any(), pos: kani::any() };
    let bars = Bars { horizontal: any(), vertical: any() };
    let (side, asked) = if kani::any() { (Side::Horizontal, bars.horizontal) } else { (Side::Vertical, bars.vertical) };
    let [size, mask, min, max, page, pos, track] = info_words(bars, side);
    assert_eq!((size, mask), (28, 0x17));
    assert_eq!(Bar { min: min.cast_signed(), max: max.cast_signed(), page, pos: pos.cast_signed() }, asked);
    assert_eq!(track, pos);
    if let Some(after) = set_empty(Some(bars), side, kani::any()) {
        let [_, _, min, max, page, pos, track] = info_words(after, side);
        assert!((min, max, pos, track) == (0, 0, 0, 0) && page <= 1);
    }
}
