use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn a_pair_packs_low_words(high: u32, low: u32) {
        let value = Pair { high, low }.value();
        prop_assert_eq!((value >> 16, value & 0xFFFF), (high & 0xFFFF, low & 0xFFFF));
    }

    #[test]
    fn a_string_id_names_a_block(id: u32) {
        let (block, index) = string_block(id);
        prop_assert!(index < 16);
        prop_assert_eq!(block.wrapping_sub(1).wrapping_mul(16).wrapping_add(index), id & 0xFFFF);
    }

    #[test]
    fn times_wrap_around(first: u32, after in 0..1000_u32, limit in 0..1000_u32) {
        prop_assert_eq!(Times { first, second: first.wrapping_add(after) }.within(limit), after <= limit);
    }

    #[test]
    fn a_wait_answer_counts_from_zero(index: u32) {
        prop_assert_eq!(wait_object(index), index);
    }

    #[test]
    fn a_handle_array_takes_four_bytes_each(count in 0..1000_usize) {
        prop_assert_eq!(handle_bytes(count), count.wrapping_mul(4));
        prop_assert_eq!(handle_bytes(usize::MAX), usize::MAX);
    }
}
