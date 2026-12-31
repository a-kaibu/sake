use proptest::prelude::*;

use super::super::images::{Images, SizeWord, UnmeasuredImages, packed};
use super::super::metrics::Metrics;

#[test]
fn a_list_widens_the_rows() {
    let small = Images { list: 7, width: 16, height: 16 };
    let large = Images { list: 9, width: 20, height: 20 };
    // 付ける一覧、前の一覧、字下げ、高さ、画像が取る幅。
    let steps = [(Some(small), 0, 19, 18, 19), (Some(large), 7, 23, 20, 23), (None, 9, 23, 18, 0)];
    let mut metrics = Metrics::default();
    for (images, old, indent, height, slot) in steps {
        assert_eq!(metrics.set_images(images), Ok(old));
        assert_eq!((metrics.indent, metrics.height, metrics.image_slot()), (indent, height, slot));
    }
}

#[test]
fn a_tall_font_widens_the_indent_with_the_list() {
    let mut metrics = Metrics::default();
    metrics.set_font(37);
    let images = |side| Some(Images { list: 1, width: side, height: side });
    assert_eq!(metrics.set_images(images(16)), Ok(0));
    assert_eq!((metrics.indent, metrics.height), (19, 40));
    assert_eq!(metrics.set_images(images(20)), Ok(1));
    assert_eq!(metrics.indent, 39);
}

proptest! {
    #[test]
    fn the_font_sets_an_even_height_unless_one_was_set(tall in 1..200_i32, odd: bool) {
        let mut metrics = Metrics { odd_heights: odd, ..Metrics::default() };
        metrics.set_font(tall);
        prop_assert!(metrics.height >= tall.saturating_add(2) && metrics.height <= tall.saturating_add(3));
        prop_assert!(odd || metrics.height & 1 == 0);
        prop_assert_eq!(metrics.set_height(40).is_some(), true);
        metrics.set_font(tall);
        prop_assert_eq!(metrics.height, 40);
    }

    #[test]
    fn a_refused_list_changes_nothing(width in 0..64_i32, height in 0..64_i32) {
        let mut metrics = Metrics::default();
        let outcome = metrics.set_images(Some(Images { list: 1, width, height }));
        if width < 8 || height < 8 || height & 1 != 0 {
            prop_assert_eq!(outcome, Err(UnmeasuredImages));
            prop_assert_eq!(metrics, Metrics::default());
        } else {
            prop_assert_eq!(outcome, Ok(0));
            prop_assert_eq!(metrics.image_slot(), width.saturating_add(3));
            prop_assert!(metrics.indent >= metrics.image_slot() && metrics.height >= height.max(18));
        }
    }

    #[test]
    fn a_size_word_keeps_both_sides(width in any::<u16>(), height in any::<u16>(), list in any::<u32>()) {
        let images = Images::unpacked(list, SizeWord(packed(Some([u32::from(width), u32::from(height)]))));
        prop_assert_eq!(images, Images { list, width: i32::from(width), height: i32::from(height) });
    }
}
