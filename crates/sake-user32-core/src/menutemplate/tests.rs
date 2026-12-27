use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn item_words_split_into_their_bits(flags in any::<u32>(), info in any::<u32>()) {
        let masks = Masks { kinds: 0x6B64, states: 0x000B };
        let known = flags & !(0x6B64 | 0x000B | 0x0010 | 0x0080) == 0;
        let want = known.then_some(Old { kind: flags & 0x6B64, state: flags & 0x000B, marks: Marks { popup: flags & 0x10 != 0, last: flags & 0x80 != 0 } });
        prop_assert_eq!(old(flags, masks), want);
        prop_assert_eq!(extended(info), (info & !0x81 == 0).then_some(Marks { popup: info & 1 != 0, last: info & 0x80 != 0 }));
        let moved = justified(flags);
        prop_assert_eq!(moved & 4, 0);
        prop_assert_eq!(moved & !0x4004, flags & !0x4004);
        prop_assert_eq!(moved & 0x4000 != 0, flags & 0x4004 != 0);
    }

    #[test]
    fn reading_positions_advance(at in 0usize..100_000, skip in any::<u16>(), base in any::<u32>(), offset in any::<u32>(), next in any::<u32>()) {
        let got = aligned(at);
        prop_assert!(got >= at && got.saturating_sub(at) < 4 && got.checked_rem(4) == Some(0));
        prop_assert_eq!(skipped(at, skip), at.saturating_add(usize::from(skip)));
        prop_assert_eq!(address(Within { base, at: offset }), base.wrapping_add(offset));
        let room = to_page_end(next, Page(0x1000));
        prop_assert!((1..=0x1000).contains(&room));
        prop_assert_eq!(next.wrapping_add(room) & 0xFFF, 0);
        prop_assert_eq!(to_page_end(next, Page(0)), 0);
    }
}
