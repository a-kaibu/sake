//! 番地・数・長さの計算の性質。広い整数や素直な式と比べる。

use proptest::prelude::{any, prop_assert_eq, proptest};

use super::{Base, Cells, Kept, Selection, Width, advanced, array_len, block_of, coordinates, offsets_len, script_of, total};

fn narrow(wide: i128) -> Option<i32> {
    i32::try_from(wide).ok()
}

proptest! {
    #[test]
    fn the_script_is_the_low_ten_bits(analysis in any::<u16>()) {
        prop_assert_eq!(script_of(analysis), analysis % 1024);
    }

    #[test]
    fn glyphs_are_measured_in_blocks_of_sixty_four(glyph in any::<u16>()) {
        prop_assert_eq!(block_of(glyph), glyph / 64);
    }

    #[test]
    fn addresses_are_offset_from_their_base(base in any::<u32>(), bytes in any::<u32>()) {
        let wide = u64::from(base).wrapping_add(u64::from(bytes));
        prop_assert_eq!(Base(base).offset(bytes), u32::try_from(wide).ok());
        prop_assert_eq!(u64::from(Base(base).wrapping(bytes)), wide % 0x1_0000_0000);
    }

    #[test]
    fn cells_are_sixteen_apart(base in any::<u32>(), first in 0u32..256, end in 0u32..512) {
        let expected: Vec<u32> = (first..end).filter(|at| at.wrapping_sub(first) % 16 == 0).filter_map(|at| u32::try_from(u64::from(base).wrapping_add(u64::from(at))).ok()).collect();
        prop_assert_eq!(Cells { base, first, end }.addresses().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn lengths_are_counted(count in any::<u32>()) {
        let wide = u64::from(count);
        prop_assert_eq!(array_len::<2>(count), usize::try_from(wide.wrapping_mul(2)).ok());
        prop_assert_eq!(coordinates(count), u32::try_from(wide.wrapping_mul(2)).ok());
        let glyphs = usize::try_from(count).unwrap_or_default();
        prop_assert_eq!(u64::try_from(offsets_len(glyphs)).ok(), Some(wide.wrapping_mul(8)));
    }

    #[test]
    fn widths_add_up(left in any::<i32>(), used in any::<i32>(), steps in proptest::collection::vec(-1000i32..1000, 0..8)) {
        let sum = steps.iter().map(|step| i128::from(*step)).sum::<i128>();
        prop_assert_eq!(total(&steps), narrow(sum));
        prop_assert_eq!(advanced(left, &steps), narrow(sum.wrapping_add(i128::from(left))));
        let slack = i128::from(left).wrapping_sub(i128::from(used)).clamp(i128::from(i32::MIN), i128::from(i32::MAX));
        prop_assert_eq!(Some(Width { room: left, used }.slack()), narrow(slack));
    }

    #[test]
    fn a_selection_covers_its_columns(x in any::<i32>(), y in any::<i32>(), height in any::<i32>(), start in -1000i64..1000, end in -1000i64..1000) {
        let edges = Selection { origin: [x, y], height, columns: [start, end] }.edges();
        let (x, y) = (i64::from(x), i64::from(y));
        prop_assert_eq!(edges, [x.wrapping_add(start), y, x.wrapping_add(end), y.wrapping_add(i64::from(height))]);
    }

    #[test]
    fn kept_characters_are_counted(kept in 0usize..100, at in 0usize..200, trailing in any::<bool>()) {
        prop_assert_eq!(Kept(kept).room_from(at), if kept > at { kept.wrapping_sub(at) } else { 0 });
        let past = if at > kept { at.wrapping_sub(kept) } else { 0 };
        prop_assert_eq!(Kept(kept).dropped_before(at, trailing), past.wrapping_add(usize::from(trailing)));
    }
}
