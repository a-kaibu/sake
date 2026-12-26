//! 画素のブロックの番地の計算の性質。

use proptest::prelude::*;
use sake_image::{Format, Rect, Size};

use super::{Grid, Tail, column, end_column, last_byte, lines, to_right};

proptest! {
    /// 隣の行は行の幅だけ離れ、占めるバイト数は行の数だけの幅。
    #[test]
    fn rows_are_a_stride_apart(at: u32, stride: u32, y in 0_u32..u32::MAX) {
        let grid = Grid { at, stride };
        prop_assert_eq!(grid.row(0), at);
        prop_assert_eq!(grid.shifted(y).row(0), at.wrapping_add(y));
        prop_assert_eq!(grid.overruns(y), u64::from(at).wrapping_add(u64::from(y)) > u64::from(u32::MAX));
        prop_assert_eq!(grid.row(y.wrapping_add(1)), grid.row(y).wrapping_add(stride));
        prop_assert_eq!(grid.area(y.wrapping_add(1)), grid.area(y).wrapping_add(u64::from(stride)));
        prop_assert_eq!(u64::from(grid.wrapped_area(y)), grid.area(y) & u64::from(u32::MAX));
        prop_assert_eq!(grid.size(y), u32::try_from(grid.area(y)).ok());
        let after = Grid { at, stride: at };
        prop_assert_eq!(grid.size_before(y, after), u32::try_from(grid.area(y).saturating_add(u64::from(at))).ok());
    }

    /// 列の始まる所は、前の画素のビット数と同じ。中の画素の数は、そのバイトの初めの列からの数。
    #[test]
    fn a_column_starts_after_the_pixels_before_it(at in 0..Format::ALL.len(), x: u32) {
        let format = Format::ALL[at];
        let bits = u64::from(format.bits());
        let found = column(format, x);
        let before = u64::from(x).wrapping_mul(bits);
        prop_assert_eq!(found.byte, before / 8);
        prop_assert_eq!(found.aligned, before % 8 == 0);
        prop_assert_eq!(found.span(x), found.inner.saturating_add(x));
        let first = u64::from(x).wrapping_sub(u64::from(found.inner)).wrapping_mul(bits);
        prop_assert_eq!(first, if bits < 8 { found.byte.wrapping_mul(8) } else { before });
    }

    /// 矩形の行の数と右端は、収まるかぎり大きさと同じ。
    #[test]
    fn a_rectangle_covers_its_rows_and_columns(x in 0_u32..1000, y in 0_u32..1000, width in 0_u32..1000, height in 0_u32..1000) {
        let rect = Rect { x, y, size: Size { width, height } };
        prop_assert_eq!(lines(rect).count(), usize::try_from(height).unwrap());
        prop_assert_eq!(end_column(rect).checked_sub(x), Some(width));
        prop_assert_eq!(to_right(Size { width, height }, rect), width.saturating_sub(x));
    }

    /// 最後のバイトは長さより一つ前で、残すビットは元の値のまま。
    #[test]
    fn the_last_byte_of_a_row_keeps_the_bits_outside(row in 0_u32..1000, old: u8, new: u8, kept: u8) {
        prop_assert_eq!(last_byte(usize::try_from(row).unwrap()), Some(row.saturating_sub(1)));
        let merged = Tail { old, kept }.over(new);
        prop_assert_eq!(merged & kept, old & kept);
        prop_assert_eq!(merged & !kept, new & !kept);
    }
}
