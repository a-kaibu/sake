//! 画面に付いて動く値の性質の試験。

use proptest::prelude::*;
use sake_geom::{Rect, Size};

use super::{Limits, Metric, floored, min_max_words, on_screen, over_parent};
use crate::insets::Insets;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 最大化の窓は画面を枠の幅だけ四方に広げた大きさで、上限は画面の差だけ動く。
    #[test]
    fn the_maximized_window_covers_the_screen_and_its_frame(width in 640i32..4096, height in 480i32..4096, border in 0i32..16, edge in 0i32..4) {
        let screen = Size { width, height };
        let limits = Limits { min: Size { width: 112, height: 27 }, max: Size { width: 1036, height: 780 } };
        let words = min_max_words(screen, Insets { border, top: 0, edge }, limits);
        let frame = border.saturating_add(edge);
        let outer = frame.saturating_add(frame);
        let corner = frame.saturating_neg();
        prop_assert_eq!(words, [0, 0, width.saturating_add(outer), height.saturating_add(outer), corner, corner, 112, 27, width.saturating_add(12), height.saturating_add(12)]);
    }

    /// 画面に付いて動かない番号は値のまま。
    #[test]
    fn other_metrics_do_not_follow_the_screen(index in 2i32..16, value in any::<i32>(), width in any::<i32>(), height in any::<i32>()) {
        prop_assert_eq!(on_screen(Size { width, height }, Metric { index, value }), value);
    }

    /// 下限より大きい長方形は変わらない。
    #[test]
    fn a_large_rect_is_kept(left in -100i32..100, top in -100i32..100) {
        let rect = Rect { left, top, right: left.saturating_add(500), bottom: top.saturating_add(500) };
        prop_assert_eq!(floored(rect, Size { width: 112, height: 27 }), rect);
    }
}

proptest! {
    #[test]
    fn the_centre_is_half_the_size(width in 0i32..10_000, height in 0i32..10_000) {
        let got = super::centred(Size { width, height });
        prop_assert_eq!((got.x, got.y), (width.checked_div(2).unwrap_or(0), height.checked_div(2).unwrap_or(0)));
    }
}

proptest! {
    /// 子の最大化は親のクライアントを枠の幅だけ広げた大きさで、他の語は変わらない。
    #[test]
    fn a_child_maximizes_over_its_parent(words in any::<[i32; 10]>(), width in 0i32..4096, height in 0i32..4096, border in 0i32..16) {
        let got = over_parent(words, Size { width, height }, Insets { border, top: border, edge: 0 });
        let grown = [width.saturating_add(border.saturating_mul(2)), height.saturating_add(border.saturating_mul(2))];
        prop_assert_eq!(got.get(2..4), Some(grown.as_slice()));
        prop_assert_eq!(got.get(..2), words.get(..2));
        prop_assert_eq!(got.get(4..), words.get(4..));
    }
}
