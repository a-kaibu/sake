//! 絵の画素を貸す長方形の規則 (`GdipBitmapLockBits`)。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};

/// 長方形 `words` (左, 上, 幅, 高さ) の右と下の端が、大きさ `plane` の中にあるか。幅と高さは 0 でもよい。
///
/// # 契約
/// - 後: 左と幅の和も上と高さの和も 32 ビットに収まって、`plane` の幅と高さ以下なら真
#[must_use]
pub fn ends_inside(words: [u32; 4], plane: Size<u32>) -> bool {
    let [x, y, width, height] = words;
    let fits = |start: u32, length: u32, most: u32| start.checked_add(length).is_some_and(|end| end <= most);
    fits(x, width, plane.width) && fits(y, height, plane.height)
}

/// 貸せる長方形か。
///
/// # 契約
/// - 後: 幅と高さが正で、[`ends_inside`] なら真
#[must_use]
pub fn lendable(words: [u32; 4], plane: Size<u32>) -> bool {
    let [_, _, width, height] = words;
    width != 0 && height != 0 && ends_inside(words, plane)
}

/// 全体を貸すときの高さ。`stride` は行の幅のバイト数 (下から上の絵は負の 32 ビット)。
///
/// # 契約
/// - 後: `plane` の高さと、行の幅との積が 31 ビットに収まる最大の高さの小さい方。行の幅が 0 なら `plane` の高さ
#[must_use]
pub fn whole_height(plane: Size<u32>, stride: u32) -> u32 {
    let most = i32::MAX.cast_unsigned().checked_div(stride.cast_signed().unsigned_abs());
    most.map(|most| plane.height.min(most)).absent(Absent::DividedByZero, plane.height)
}

#[cfg(test)]
mod tests {
    use super::{ends_inside, lendable, whole_height};
    use proptest::prelude::*;
    use sake_geom::Size;

    proptest! {
        #[test]
        fn a_lent_rectangle_lies_in_the_picture(words in [0..40u32, 0..40, 0..40, 0..40], width in 0..40u32, height in 0..40u32) {
            let [x, y, w, h] = words;
            let end = |start: u32, length: u32| u64::from(start).saturating_add(u64::from(length));
            let held = end(x, w) <= u64::from(width) && end(y, h) <= u64::from(height);
            prop_assert_eq!(ends_inside(words, Size { width, height }), held);
            prop_assert_eq!(lendable(words, Size { width, height }), held && w > 0 && h > 0);
        }

        #[test]
        fn a_wrapping_end_is_outside(x in 1..u32::MAX, width in 0..u32::MAX) {
            let held = ends_inside([x, 0, width, 1], Size { width: u32::MAX, height: 1 });
            prop_assert_eq!(held, u32::try_from(u64::from(x).saturating_add(u64::from(width))).is_ok());
        }

        #[test]
        fn the_whole_picture_stays_within_31_bits(width in 1..100u32, height in any::<u32>(), stride in 1..i32::MAX) {
            let rows = whole_height(Size { width, height }, stride.cast_unsigned());
            prop_assert_eq!(whole_height(Size { width, height }, stride.wrapping_neg().cast_unsigned()), rows);
            let bytes = u64::from(rows).saturating_mul(u64::from(stride.cast_unsigned()));
            prop_assert!(rows <= height && bytes <= u64::from(i32::MAX.cast_unsigned()));
        }
    }
}
