use super::{Past, Registers, Word, byte_len, rebase, turn};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn words_and_bytes_past_a_base(base in any::<u32>(), index in any::<u32>()) {
        let wide = u64::from(base).wrapping_add(u64::from(index).wrapping_mul(4));
        prop_assert_eq!(u64::from(Word { base, index }.address()), wide & 0xFFFF_FFFF);
        let sum = u64::from(base).wrapping_add(u64::from(index));
        prop_assert_eq!(u64::from(Past { base, skip: index }.wrapped()), sum & 0xFFFF_FFFF);
        prop_assert_eq!(Past { base, skip: index }.checked(), u32::try_from(sum).ok());
    }

    #[test]
    fn indices_move_by_the_base(before in vec(any::<u32>(), 0..16), base in any::<u32>()) {
        let mut order = before.clone();
        rebase(&mut order, base);
        let back: Vec<u32> = order.iter().map(|index| index.wrapping_sub(base)).collect();
        prop_assert_eq!(back, before);
    }

    #[test]
    fn registers_stay_inside_the_bank(first in any::<u32>(), count in 0u32..200, limit in 0u32..200) {
        let asked = Registers { first, count, limit };
        let fits = u64::from(first).wrapping_add(u64::from(count)) <= u64::from(limit);
        prop_assert_eq!(asked.range().map(|range| (range.start, range.count())), fits.then_some((first, usize::try_from(count).unwrap_or_default())));
        prop_assert_eq!(asked.bytes(), usize::try_from(count).unwrap_or_default().wrapping_mul(16));
    }

    #[test]
    fn words_are_four_bytes(words in any::<u32>()) {
        let wide = u64::from(words).wrapping_mul(4);
        prop_assert_eq!(byte_len(usize::try_from(words).unwrap_or_default()), u32::try_from(wide).ok());
    }

    #[test]
    fn the_front_goes_to_the_back(before in vec(any::<u8>(), 0..8)) {
        let mut ring = before.clone();
        turn(&mut ring);
        let wanted: Vec<u8> = before.iter().skip(1).chain(before.first()).copied().collect();
        prop_assert_eq!(ring, wanted);
    }
}
