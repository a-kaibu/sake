use proptest::prelude::*;

use super::{At, Ends, Indexed, Wide, Region, Seen, Walk, Within, above, page_of, total, total_count};
use crate::memory::pages::PAGE;
use crate::word::Word;

proptest! {
    #[test]
    fn words_are_four_bytes_apart(base: u32, index: u32) {
        prop_assert_eq!(Indexed { base, index }.address(), base.wrapping_add(index.wrapping_mul(4)));
    }

    #[test]
    fn words_are_their_width_apart(base: u32, index: u32, wide: bool) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        prop_assert_eq!(Indexed { base, index }.address_in(word), base.wrapping_add(index.wrapping_mul(word.size())));
    }

    #[test]
    fn wide_offsets_go_both_ways(base: u64, offset: u64) {
        let wide = Wide { base, offset };
        prop_assert_eq!(wide.address().wrapping_sub(offset), base);
        prop_assert_eq!(wide.back().wrapping_add(offset), base);
    }

    #[test]
    fn an_offset_lands_after_the_base(base: u32, offset: u32) {
        prop_assert_eq!(At { base, offset }.address(), base.wrapping_add(offset));
        prop_assert_eq!(At { base, offset }.back().wrapping_add(offset), base);
    }

    #[test]
    fn a_region_holds_its_bytes_only(base: u32, len: u32, addr: u32) {
        let region = Region { base, len: len.min(u32::MAX.saturating_sub(base)) };
        let end = u64::from(region.base).saturating_add(u64::from(region.len));
        prop_assert_eq!(region.contains(addr), addr >= base && u64::from(addr) < end);
        prop_assert_eq!(region.offset_of(addr).wrapping_add(base), addr);
    }

    #[test]
    fn a_region_ends_after_its_length(base: u32, len: u32) {
        let region = Region { base, len };
        let sum = u64::from(base).saturating_add(u64::from(len));
        prop_assert_eq!(region.end().map(u64::from), u32::try_from(sum).ok().map(u64::from));
        let pages = region.pages();
        prop_assert_eq!(pages.first, base);
        prop_assert_eq!(u64::from(pages.end), sum.min(u64::from(u32::MAX)));
        prop_assert_eq!(u64::from(region.clamped_end()), sum.min(u64::from(u32::MAX)));
    }

    #[test]
    fn ends_count_both_ends(first: u32, more in 0u32..u32::MAX) {
        let ends = Ends { first: first.min(u32::MAX.saturating_sub(more)), last: first.min(u32::MAX.saturating_sub(more)).saturating_add(more) };
        prop_assert_eq!(u64::from(ends.len()), u64::from(more).saturating_add(1));
        prop_assert!(!ends.is_empty());
    }

    #[test]
    fn the_rest_of_the_space_reaches_its_top(first in 1u32..) {
        prop_assert_eq!(above(first).saturating_add(u64::from(first)), 1u64 << 32);
    }

    #[test]
    fn a_page_start_is_at_or_below(addr: u64) {
        let page = page_of(addr);
        prop_assert!(page <= addr && addr.saturating_sub(page) < u64::from(PAGE));
        prop_assert_eq!(page.checked_rem(u64::from(PAGE)), Some(0));
    }

    #[test]
    fn totals_saturate(lens in proptest::collection::vec(any::<u32>(), 0..5)) {
        let exact = lens.iter().fold(0u64, |sum, len| sum.saturating_add(u64::from(*len)));
        prop_assert_eq!(u64::from(total(lens.iter().copied())), exact.min(u64::from(u32::MAX)));
        let counts = lens.iter().map(|len| usize::try_from(*len).unwrap_or(usize::MAX));
        prop_assert_eq!(total_count(counts.clone()), counts.fold(0usize, usize::saturating_add));
    }

    #[test]
    fn a_piece_fits_up_to_the_end(len: u32, into: u32, size: u32) {
        let fits = Within { len, into, size }.fits();
        prop_assert_eq!(fits, u64::from(into).saturating_add(u64::from(size)) <= u64::from(len));
    }

    #[test]
    fn runs_cover_the_view_and_alternate(pattern in proptest::collection::vec(any::<bool>(), 1..16), base in 0u32..0x1000, offset in 0u32..0x1000) {
        let base = base.saturating_mul(PAGE);
        let offset = offset.saturating_mul(PAGE);
        let len = u32::try_from(pattern.len()).unwrap_or(0).saturating_mul(PAGE);
        let at_place = |place: u32| {
            let index = usize::try_from(place.saturating_sub(offset) / PAGE).unwrap_or(usize::MAX);
            pattern.get(index).copied() == Some(true)
        };
        let mut at = 0;
        let mut before = None;
        while at < len {
            let run = Walk { base, offset, len, at }.run(at_place);
            prop_assert_eq!(run.addr, base.saturating_add(at));
            prop_assert_eq!(run.backing, offset.saturating_add(at));
            prop_assert!(run.next > at && run.next <= len && run.len == run.next.saturating_sub(at));
            for page in (at..run.next).step_by(usize::try_from(PAGE).unwrap_or(1)) {
                prop_assert_eq!(at_place(offset.saturating_add(page)), run.committed);
            }
            prop_assert!(before != Some(run.committed));
            before = Some(run.committed);
            at = run.next;
        }
    }

    #[test]
    fn a_place_and_its_address_agree(base in 0u32..0x10_0000, offset in 0u32..0x10_0000, len in 1u32..0x1_0000, into in 0u32..0x1_0000, place: u32) {
        let seen = Seen { base, offset, len };
        let into = into.checked_rem(len).unwrap_or(0);
        let page = base.saturating_add(into);
        prop_assert_eq!(seen.address_of(seen.place(page)), Some(page));
        match seen.address_of(place) {
            Some(addr) => prop_assert_eq!(seen.place(addr), place),
            None => prop_assert!(place < offset || place.saturating_sub(offset) >= len),
        }
    }
}
