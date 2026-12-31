//! 並びの性質の試験。行き先の意味を素直に書いた数え方と比べ、長方形は点を一つずつ見る数え方と比べる。

use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use proptest::sample::Index;
use sake_raster::geom::Rect;

use super::{Slot, apart, covers, move_to, remeasure_flags, there};

/// 互いに違う名前の兄弟の並び (0〜7 の一部の順列)。
fn siblings() -> impl Strategy<Value = Vec<u8>> {
    proptest::sample::subsequence((0u8..8).collect::<Vec<_>>(), 1..=8).prop_shuffle()
}

/// 行き先。並びに無い名前や自身の後ろも混ぜる。
fn slot() -> impl Strategy<Value = Slot<u8>> {
    prop_oneof![Just(Slot::Top), Just(Slot::Bottom), (0u8..10).prop_map(Slot::Under)]
}

/// `window` を抜いた並びの、行き先の場所に差した並び。行き先が決まらなければ `None`。
fn by_hand(siblings: &[u8], window: u8, slot: Slot<u8>) -> Option<Vec<u8>> {
    let mut others: Vec<u8> = siblings.iter().copied().filter(|other| *other != window).collect();
    match slot {
        Slot::Top => others.insert(0, window),
        Slot::Bottom => others.push(window),
        Slot::Under(above) => {
            let at = others.iter().position(|other| *other == above)?;
            others.insert(at.saturating_add(1), window);
        }
    }
    Some(others)
}

/// 点 (-4〜11 の格子) が長方形の中にあるもの。
fn points(rect: Rect<i32>) -> Vec<(i32, i32)> {
    (-4..12).flat_map(|x| (-4..12).map(move |y| (x, y))).filter(|(x, y)| rect.left <= *x && *x < rect.right && rect.top <= *y && *y < rect.bottom).collect()
}

/// 空でない、格子の中の長方形。
fn rect() -> impl Strategy<Value = Rect<i32>> {
    (-4..8, -4..8, 1..5, 1..5).prop_map(|(left, top, width, height): (i32, i32, i32, i32)| Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_move_takes_only_the_window_to_its_slot(siblings in siblings(), pick in any::<Index>(), slot in slot()) {
        let window = siblings[pick.index(siblings.len())];
        let mut moved = siblings.clone();
        if let Some(expected) = by_hand(&siblings, window, slot) {
            move_to(&mut moved, window, &slot);
            prop_assert_eq!(moved, expected);
        } else {
            prop_assert_eq!(there(&siblings, &window, &slot), None);
        }
    }

    #[test]
    fn a_window_is_there_only_after_moving_changes_nothing(siblings in siblings(), pick in any::<Index>(), slot in slot()) {
        let window = siblings[pick.index(siblings.len())];
        let expected = by_hand(&siblings, window, slot).map(|after| after == siblings);
        prop_assert_eq!(there(&siblings, &window, &slot), expected);
        if expected.is_some() {
            let mut moved = siblings.clone();
            move_to(&mut moved, window, &slot);
            prop_assert_eq!(there(&moved, &window, &slot), Some(true));
        }
    }

    #[test]
    fn rectangles_are_compared_like_their_points(one in rect(), other in rect()) {
        let (first, second) = (points(one), points(other));
        prop_assert_eq!(apart(one, other), first.iter().all(|point| !second.contains(point)));
        prop_assert_eq!(covers(one, other), second.iter().all(|point| first.contains(point)));
        prop_assert!(!(apart(one, other) && covers(one, other)));
    }
}

proptest! {
    #[test]
    fn remeasuring_drops_the_show_and_reframes(changed in any::<u32>()) {
        let got = remeasure_flags(changed);
        prop_assert_eq!(got & 0x40, 0);
        prop_assert_eq!(got & 0x0100_0024, 0x0100_0024);
        prop_assert_eq!(got & !0x0100_0064, changed & !0x0100_0064);
    }
}

#[test]
fn measured_remeasure_flags() {
    assert_eq!(remeasure_flags(0x1857), 0x0100_1837);
    assert_eq!(remeasure_flags(0x185b), 0x0100_183f);
}
