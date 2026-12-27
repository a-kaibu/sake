use proptest::prelude::{any, prop_assert_eq, proptest};

use sake_geom::Rect;

use super::{Rows, Slices, Stride, dword_length, extent, signed_extent};

proptest! {
    #![proptest_config(crate::samples::config())]

    #[test]
    fn a_stride_wraps_like_guest_pointers(base in any::<u32>(), step in any::<u32>(), index in any::<u32>()) {
        let wide = u128::from(index).wrapping_mul(u128::from(step)).wrapping_add(u128::from(base));
        let stride = Stride { base, step };
        prop_assert_eq!(u128::from(stride.at(index)), wide & u128::from(u32::MAX));
        prop_assert_eq!(stride.checked(index), u32::try_from(wide).ok());
    }

    #[test]
    fn rows_end_after_the_last_line(pitch in any::<u32>(), line in any::<u32>(), height in any::<u32>()) {
        let wide = u128::from(height.saturating_sub(1)).wrapping_mul(u128::from(pitch)).wrapping_add(u128::from(line));
        prop_assert_eq!(Rows { pitch, line, height }.length(), u32::try_from(wide).ok());
    }

    #[test]
    fn slices_end_after_the_last_one(pitch in any::<u32>(), line in any::<u32>(), height in any::<u32>(), apart in any::<u32>(), depth in any::<u32>()) {
        let rows = Rows { pitch, line, height };
        let last = u128::from(depth.saturating_sub(1)).wrapping_mul(u128::from(apart));
        let wide = rows.length().and_then(|one| u32::try_from(last.wrapping_add(u128::from(one))).ok());
        prop_assert_eq!(Slices { rows, pitch: apart, depth }.length(), wide);
    }

    #[test]
    fn an_extent_stops_at_zero(rect in any::<[u32; 4]>()) {
        let [left, top, right, bottom] = rect.map(i64::from);
        let [l, t, r, b] = rect;
        let size = extent(Rect { left: l, top: t, right: r, bottom: b });
        prop_assert_eq!((i64::from(size.width), i64::from(size.height)), (right.saturating_sub(left).max(0), bottom.saturating_sub(top).max(0)));
    }

    #[test]
    fn a_signed_extent_refuses_flipped_rectangles(rect in any::<[i32; 4]>()) {
        let [left, top, right, bottom] = rect.map(i64::from);
        let [l, t, r, b] = rect.map(i32::cast_unsigned);
        let size = signed_extent(Rect { left: l, top: t, right: r, bottom: b });
        // 差は 32 ビットの符号付きの範囲で止まる。
        let span = |from: i64, to: i64| u32::try_from(to.saturating_sub(from).min(i64::from(i32::MAX))).ok();
        prop_assert_eq!(size.map(|size| (size.width, size.height)), span(left, right).zip(span(top, bottom)));
    }

    #[test]
    fn words_take_four_bytes_each(words in any::<u32>()) {
        let words = usize::try_from(words).expect("収まる");
        let wide = u64::try_from(words).expect("収まる").saturating_mul(4);
        prop_assert_eq!(dword_length(words), u32::try_from(wide).ok());
    }
}
