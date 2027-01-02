use proptest::prelude::*;
use sake_vector::form::Format;
use sake_vector::image::Image;

use super::{Shelf, Stored};

/// 幅 `wide` の画素 (中身の違いを幅で見分ける)。
fn image(wide: u32) -> Image {
    Image::new([wide, 1], Format { code: 87, alpha: 1 }).unwrap()
}

proptest! {
    /// 分け合う物の数を数えた小さなモデルと、棚が同じ画素を返す。
    #[test]
    fn pixels_live_while_anyone_uses_them(steps in prop::collection::vec((0..3_u8, 0..6_usize), 0..40)) {
        let mut shelf = Shelf::default();
        let mut held: Vec<(Stored, u32)> = Vec::new();
        let mut wide = 0_u32;
        for (step, pick) in steps {
            match step {
                0 => {
                    wide = wide.wrapping_add(1);
                    held.push((Stored::Own(image(wide)), wide));
                }
                1 => {
                    if let Some(at) = pick.checked_rem(held.len()) {
                        let (source, width) = held.get_mut(at).unwrap();
                        let width = *width;
                        let shared = shelf.share(source).unwrap();
                        held.push((shared, width));
                    }
                }
                _ => {
                    if let Some(at) = pick.checked_rem(held.len()) {
                        let (stored, _) = held.swap_remove(at);
                        shelf.leave(&stored);
                    }
                }
            }
            for (stored, width) in &mut held {
                prop_assert_eq!(shelf.image(stored).map(Image::pixels), Some([*width, 1]));
                prop_assert_eq!(stored.own().is_some(), matches!(stored, Stored::Own(_)));
                prop_assert_eq!(shelf.image_mut(stored).map(|image| image.pixels()), Some([*width, 1]));
            }
        }
        for (stored, _) in &held {
            shelf.leave(stored);
        }
        prop_assert!(shelf.slots.iter().all(Option::is_none));
    }
}
