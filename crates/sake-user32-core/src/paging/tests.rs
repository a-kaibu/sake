use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn runs_stay_inside_a_page(base in any::<u32>(), at in 0u32..0x4000, size in 0u32..0x4000) {
        let within = Within { base, at };
        prop_assert_eq!(address(within), base.wrapping_add(at));
        let room = to_page_end(base, Page(0x1000));
        prop_assert!((1..=0x1000).contains(&room));
        prop_assert_eq!(base.wrapping_add(room) & 0xFFF, 0);
        prop_assert_eq!(to_page_end(base, Page(0)), 0);
        let (start, len) = run(within, size, Page(0x1000));
        prop_assert_eq!(start, address(within));
        prop_assert_eq!(len, to_page_end(start, Page(0x1000)).min(size.saturating_sub(at)));
    }

    #[test]
    fn fields_extend_by_their_room(len in 0usize..1000, room in 0usize..200, unit in 1usize..3, count in any::<usize>()) {
        prop_assert_eq!(field_end(len, Field { room, unit }), len.saturating_add(room.saturating_mul(unit)));
        prop_assert_eq!(word_bytes(count), count.saturating_mul(4));
    }
}
