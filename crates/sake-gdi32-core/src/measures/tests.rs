//! 画素の数え方と座標の性質。

use proptest::prelude::*;

use super::*;

fn coordinate() -> impl Strategy<Value = i64> {
    -1000i64..1000
}

proptest! {
    #[test]
    fn pixels_are_counted(width in 0u32..100, height in 0u32..100) {
        let rows = vec![width; usize::try_from(height).expect("短い")];
        prop_assert_eq!(pixel_count(Size { width, height }), rows.iter().map(|&row| usize::try_from(row).expect("短い")).sum::<usize>());
    }

    #[test]
    fn an_offset_undoes_the_corner(x in 0u32..100, y in 0u32..100, left in coordinate(), top in coordinate()) {
        let found = offset_from(Point { x, y }, Point { x: left, y: top });
        let inside = i64::from(x) >= left && i64::from(y) >= top;
        prop_assert_eq!(found.is_some(), inside);
        if let Some((right, down)) = found {
            prop_assert_eq!((left.saturating_add(i64::from(right)), top.saturating_add(i64::from(down))), (i64::from(x), i64::from(y)));
        }
    }

    #[test]
    fn backwards_twice_is_the_same(x in coordinate(), y in coordinate()) {
        let by = Point { x, y };
        prop_assert_eq!(backwards(backwards(by)), by);
    }

    #[test]
    fn a_displacement_adds(x in -100i32..100, y in -100i32..100, right in coordinate(), down in coordinate()) {
        let moved = displaced(Point { x, y }, Point { x: right, y: down });
        prop_assert_eq!((moved.x.saturating_sub(right), moved.y.saturating_sub(down)), (i64::from(x), i64::from(y)));
    }

    #[test]
    fn inverting_twice_is_the_same(first in any::<[u8; 3]>(), mask in any::<[u8; 3]>()) {
        let [first, mask] = [first, mask].map(|[red, green, blue]| Rgb { red, green, blue });
        prop_assert_eq!(inverted(inverted(first, mask), mask), first);
    }

    #[test]
    fn only_indexed_depths_have_a_table(pick in 0usize..7) {
        let depths = [Depth::Indexed1, Depth::Indexed4, Depth::Indexed8, Depth::Rgb555, Depth::Rgb565, Depth::Rgb24, Depth::Rgb32];
        let want = [Some(2), Some(16), Some(256), None, None, None, None];
        prop_assert_eq!(depths.get(pick).map(|&depth| table_colors(depth)), want.get(pick).copied());
    }

    #[test]
    fn four_bytes_for_each_entry(first in 0usize..300, count in 0usize..300) {
        let end = first.saturating_add(count);
        prop_assert_eq!(entry_bytes(first..end), vec![[0u8; 4]; count].as_flattened().len());
    }

    #[test]
    fn the_halves_make_the_word(word in any::<u32>()) {
        let [a, b] = low_word(word).to_le_bytes();
        let [c, d] = high_word(word).to_le_bytes();
        prop_assert_eq!(u32::from_le_bytes([a, b, c, d]), word);
    }

    #[test]
    fn the_primary_language_is_ten_bits(locale in any::<u32>()) {
        prop_assert_eq!(u32::from(primary_language(locale)), locale.checked_rem(1024).expect("0 でない"));
    }
}
