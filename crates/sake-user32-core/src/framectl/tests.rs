use proptest::prelude::*;

use super::*;

/// 扱う状態の語の全て。
fn controls() -> impl Strategy<Value = Control> {
    (prop::sample::select(vec![(DFC_BUTTON, BUTTON_PUSH), (DFC_SCROLL, 0), (DFC_SCROLL, 1), (DFC_SCROLL, 2), (DFC_SCROLL, 3)]), 0_u32..0x100)
        .prop_filter_map("扱わない状態", |((kind, shape), bits)| read(Asked { kind, state: shape | (bits << 8) }))
}

proptest! {
    #[test]
    fn a_frame_stays_in_its_box_and_shrinks_by_two(control in controls(), left in -50_i32..50, top in -50_i32..50, width in 5_i32..=17, height in 5_i32..=17) {
        let (right, bottom) = (left.saturating_add(width), top.saturating_add(height));
        let rect = [left, top, right, bottom];
        let drawn = frame(control, rect).expect("17 までは描く");
        for &([l, t, r, b], _) in drawn.fills.iter().chain(&drawn.glyphs) {
            prop_assert!(l >= left && t >= top && r <= right.saturating_add(1) && b <= bottom.saturating_add(1));
        }
        prop_assert_eq!(drawn.rect, [left.saturating_add(2), top.saturating_add(2), right.saturating_sub(2), bottom.saturating_sub(2)]);
        prop_assert!(drawn.done);
        prop_assert_eq!(drawn.glyphs.is_empty(), !control.is_arrow());
    }

    #[test]
    fn a_small_box_is_painted_and_refused(control in controls(), width in -4_i32..5, height in -4_i32..5) {
        let drawn = frame(control, [1, 1, width.saturating_add(1), height.saturating_add(1)]).expect("小さい箱は描く");
        prop_assert!(!drawn.done);
        prop_assert!(drawn.glyphs.is_empty());
    }

    #[test]
    fn only_an_arrow_has_a_largest_side(control in controls(), side in 18_i32..100) {
        prop_assert_eq!(frame(control, [0, 0, side, side]).is_some(), !control.is_arrow());
    }
}
