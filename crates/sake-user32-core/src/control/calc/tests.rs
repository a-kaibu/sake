use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

use super::*;

proptest! {
    #[test]
    fn words_split_a_value(value: u32, code in 0..0x1_0000_u32, id: u32) {
        prop_assert_eq!(high_word(value) << 16 | low_word(value), value);
        let wparam = Command { code, id }.wparam();
        prop_assert_eq!((high_word(wparam), low_word(wparam)), (code, low_word(id)));
    }

    #[test]
    fn a_bit_is_set_or_cleared(style: u32, mask: u32, on: bool) {
        let after = Bit { mask, on }.applied(style);
        prop_assert_eq!(after & mask, if on { mask } else { 0 });
        prop_assert_eq!(after & !mask, style & !mask);
    }

    #[test]
    fn static_alignment_reads_the_type_bits(high: u32) {
        let high = high & !SS_TYPEMASK;
        prop_assert!(matches!(static_align(high | SS_CENTER), Align::Center));
        prop_assert!(matches!(static_align(high | SS_RIGHT), Align::Right));
        prop_assert!(matches!(static_align(high), Align::Left));
    }

    #[test]
    fn a_child_rect_starts_at_the_origin(x in -1000..1000_i32, y in -1000..1000_i32, size in any::<(u16, u16)>()) {
        let rect = child_rect(Point { x, y }, Point { x: 3, y: 5 }, Size { width: u32::from(size.0), height: u32::from(size.1) });
        prop_assert_eq!((rect.left, rect.top), (x.wrapping_add(3), y.wrapping_add(5)));
        prop_assert_eq!((rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)), (i32::from(size.0), i32::from(size.1)));
    }

    #[test]
    fn an_image_rect_refuses_overflow(width: u16, height: u16) {
        let size = Size { width: u32::from(width), height: u32::from(height) };
        let expected = Rect { left: 1, top: 2, right: i32::from(width).wrapping_add(1), bottom: i32::from(height).wrapping_add(2) };
        prop_assert_eq!(image_rect(Point { x: 1, y: 2 }, size), Some(expected));
        prop_assert_eq!(image_rect(Point { x: i32::MAX, y: 0 }, size).is_some(), width == 0);
    }

    #[test]
    fn a_selection_packs_into_words(from in 0..0x1_0000_u32, to: u32) {
        prop_assert_eq!(selection_word(&(from..to)).map(|word| (low_word(word), high_word(word))), (to <= 0xFFFF).then_some((from, to)));
    }

    #[test]
    fn a_point_packs_into_words(x: i32, y: i32) {
        let fits = u16::try_from(x).is_ok() && u16::try_from(y).is_ok();
        let word = point_word(Point { x, y });
        prop_assert_eq!(word.is_some(), fits);
        if let Some(word) = word {
            prop_assert_eq!((low_word(word), high_word(word)), (x.cast_unsigned(), y.cast_unsigned()));
        }
    }

    #[test]
    fn positions_shift_by_the_margin(x in -100_000..100_000_i64, margin in 0..100_i64) {
        prop_assert_eq!(Along { x, margin }.from_text(), x.wrapping_sub(margin));
        prop_assert_eq!(Along { x, margin }.in_client().map(i64::from), Some(x.wrapping_add(margin)));
        prop_assert_eq!(Along { x: i64::MAX, margin }.in_client(), None);
    }

    #[test]
    fn rooms_shrink_by_the_parts(width in 0..10_000_i64, height in 0..10_000_i64, left in 0..100_i64, focused: bool) {
        let room = Room((width, height));
        prop_assert_eq!(room.above_edge(), (width, height.wrapping_sub(1)));
        prop_assert_eq!(room.beside_mark(left, focused), (width.wrapping_sub(left).wrapping_sub(i64::from(focused)), height.wrapping_sub(1)));
        prop_assert_eq!(room.right_of(left), (width.wrapping_sub(left), height));
    }

    #[test]
    fn positions_advance_across(x in -100_000..100_000_i64, y: i64, width in -100..100_i64) {
        let moved = advanced(Point { x, y }, width);
        prop_assert_eq!((moved.x, moved.y), (x.wrapping_add(width), y));
    }

    #[test]
    fn a_dib_header_names_its_depth(bits: u16, image in proptest::collection::vec(any::<u8>(), 0..32)) {
        let mut image = image;
        prop_assert_eq!(dib_bit_count(&image).is_some(), image.len() >= 16);
        image.resize(16, 0);
        image.splice(14.., bits.to_le_bytes());
        prop_assert_eq!(dib_bit_count(&image), Some(bits));
    }

    #[test]
    fn a_size_packs_into_words(width: u32, height: u32) {
        let word = size_word(Size { width, height });
        prop_assert_eq!((low_word(word), high_word(word)), (low_word(width), low_word(height)));
    }
}
