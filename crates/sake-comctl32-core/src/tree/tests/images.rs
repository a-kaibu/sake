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

proptest! {
    #[test]
    fn a_refused_list_changes_nothing(width in 0..64_i32, height in 0..64_i32) {
        let mut metrics = Metrics::default();
        let outcome = metrics.set_images(Some(Images { list: 1, width, height }));
        if width < 16 || height < 16 || height & 1 != 0 {
            prop_assert_eq!(outcome, Err(UnmeasuredImages));
            prop_assert_eq!(metrics, Metrics::default());
        } else {
            prop_assert_eq!(outcome, Ok(0));
            prop_assert_eq!(metrics.image_slot(), width.saturating_add(3));
            prop_assert!(metrics.indent >= metrics.image_slot() && metrics.height >= height);
        }
    }

    #[test]
    fn a_size_word_keeps_both_sides(width in any::<u16>(), height in any::<u16>(), list in any::<u32>()) {
        let images = Images::unpacked(list, SizeWord(packed(Some([u32::from(width), u32::from(height)]))));
        prop_assert_eq!(images, Images { list, width: i32::from(width), height: i32::from(height) });
    }
}
