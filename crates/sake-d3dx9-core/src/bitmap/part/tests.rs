use proptest::prelude::{prop_assert_eq, proptest};

use sake_geom::Rect;

use super::Part;

proptest! {
    /// 切り出した画素は、元の画像の矩形の位置の画素。
    #[test]
    fn a_cut_keeps_the_pixels_of_the_rectangle(left in 0u32..5, wide in 0u32..5, after in 1u32..4, top in 0u32..5, tall in 0u32..5, below in 1u32..4) {
        let (right, bottom) = (left.saturating_add(wide), top.saturating_add(tall));
        let (width, height) = (right.saturating_add(after), bottom.saturating_add(below));
        // 一画素は二要素で、値は画像の中の位置。
        let pixels: Vec<u32> = (0..width.saturating_mul(height).saturating_mul(2)).collect();
        let part = Part { from: Rect { left, top, right, bottom }, width };
        let size = part.size();
        prop_assert_eq!((size.width, size.height), (wide, tall));
        let at = |x: u32, y: u32| y.saturating_mul(width).saturating_add(x).saturating_mul(2);
        let wanted: Vec<u32> = (top..bottom).flat_map(|y| (left..right).flat_map(move |x| [at(x, y), at(x, y).saturating_add(1)])).collect();
        prop_assert_eq!(part.cut(&pixels, 2), Some(wanted));
    }
}
