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
        prop_assert_eq!(drawn.glyphs.is_empty(), !matches!(control.kind, Kind::Arrow(_)));
    }

    #[test]
    fn a_small_box_is_painted_and_refused(control in controls(), width in -4_i32..5, height in -4_i32..5) {
        let drawn = frame(control, [1, 1, width.saturating_add(1), height.saturating_add(1)]).expect("小さい箱は描く");
        prop_assert!(!drawn.done);
        prop_assert!(drawn.glyphs.is_empty());
    }

    #[test]
    fn only_an_arrow_has_a_largest_side(control in controls(), side in 18_i32..100) {
        prop_assert_eq!(frame(control, [0, 0, side, side]).is_some(), !matches!(control.kind, Kind::Arrow(_)));
    }
}

proptest! {
    #[test]
    fn a_grip_paints_its_face_first(left in any::<bool>(), x in -50_i32..50, y in -50_i32..50, width in -3_i32..=17, height in -3_i32..=17) {
        let rect = [x, y, x.saturating_add(width), y.saturating_add(height)];
        let drawn = grip(left, rect);
        if width <= 0 || height <= 0 {
            let drawn = drawn.expect("空の箱は描かない");
            prop_assert!(!drawn.done && drawn.fills.is_empty() && drawn.glyphs.is_empty());
        } else if width.min(height) <= 2 && width != height {
            prop_assert!(drawn.is_none());
        } else {
            let drawn = drawn.expect("17 までは描く");
            prop_assert!(drawn.done && drawn.rect == rect);
            prop_assert_eq!(drawn.fills, vec![(rect, FACE)]);
        }
    }

    #[test]
    fn a_grip_has_a_largest_side(left in any::<bool>(), side in 18_i32..100) {
        prop_assert!(grip(left, [0, 0, side, side]).is_none());
    }
}

proptest! {
    #[test]
    fn a_button_mark_paints_a_square_near_the_side(left in -50i32..50, top in -50i32..50, width in 0i32..25, height in 0i32..25, checked: bool, shape in prop::sample::select(vec![0u32, 4, 8])) {
        let control = read(Asked { kind: 4, state: shape | if checked { CHECKED } else { 0 } }).unwrap();
        let rect = [left, top, left.saturating_add(width), top.saturating_add(height)];
        let side = width.min(height);
        match frame(control, rect) {
            None => prop_assert!(side > 19),
            Some(drawn) => {
                prop_assert_eq!(drawn.done, side > 0);
                // 小さいラジオボタンは一辺より 2 画素まで外へ出る。
                let reach = side.saturating_add(2);
                for (fill, _) in &drawn.fills {
                    prop_assert!(fill[2].saturating_sub(fill[0]) <= reach && fill[3].saturating_sub(fill[1]) <= reach);
                }
            }
        }
    }
}
