//! 入れ物の確かめの性質。64 ビットで素直に計算する手本と比べ、並べて作った入れ物は端まで通る。

use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{BlobAsk, Span, Total, BLOB_HEAD, Group, HEAD, INVALID_CALL, Placed, blob_refused, chunk_end, head, head_fits, old_program};

/// 位置と大きさ。小さい値と、32 ビットの端の近くと、どの値も。
fn number() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..256, (0u32..256).prop_map(|back| u32::MAX.wrapping_sub(back)), any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_placed_container_addresses_its_table_and_chunks(data in number(), entry in number()) {
        let placed = Placed { data };
        let low = |wide: u64| u32::try_from(wide & u64::from(u32::MAX)).unwrap();
        prop_assert_eq!(placed.entry(entry), low(u64::from(data).saturating_add(u64::from(HEAD)).saturating_add(u64::from(entry).saturating_mul(4))));
        prop_assert_eq!(placed.at(entry), low(u64::from(data).saturating_add(u64::from(entry))));
    }

    #[test]
    fn old_programs_are_known_by_their_upper_half(high in prop_oneof![Just(0xFFFFu16), Just(0xFFFE), Just(0x4C50), Just(0x4C56), any::<u16>()], low in any::<u16>()) {
        let word = u32::from(high).wrapping_shl(16) | u32::from(low);
        prop_assert_eq!(old_program(word), [0xFFFF, 0xFFFE, 0x4C50, 0x4C56].contains(&high));
    }

    #[test]
    fn a_group_counts_the_product_of_its_sides(x in number(), y in number(), z in number()) {
        let wide = u128::from(x).wrapping_mul(u128::from(y)).wrapping_mul(u128::from(z));
        prop_assert_eq!(u128::from(Group { sides: [x, y, z] }.threads()), wide & u128::from(u32::MAX));
    }

    #[test]
    fn a_container_of_adjacent_chunks_is_walked_to_its_end(sizes in vec(0u32..4096, 0..8)) {
        let count = u32::try_from(sizes.len()).unwrap();
        let first = HEAD.checked_add(count.checked_mul(4).unwrap()).unwrap();
        let total = sizes.iter().try_fold(first, |at, size| at.checked_add(*size)?.checked_add(8)).unwrap();
        let words = [u32::from_le_bytes(*b"DXBC"), 0, 0, 0, 0, 1, total, count];
        let Some((chunks, mut at)) = head(&words, total) else { return Err(proptest::test_runner::TestCaseError::fail("頭を断った")) };
        prop_assert_eq!((chunks, at), (count, first));
        for size in sizes {
            prop_assert!(head_fits(at, Total(total)));
            let Some(end) = chunk_end(Span { at, size }, Total(total)) else { return Err(proptest::test_runner::TestCaseError::fail("区画を断った")) };
            at = end;
        }
        prop_assert_eq!(at, total);
    }

    #[test]
    fn a_chunk_end_agrees_with_the_wide_sum(at in number(), size in number(), total in number()) {
        let wide = u64::from(at).checked_add(8).and_then(|head| head.checked_add(u64::from(size))).unwrap();
        let wrapped = u32::try_from(wide.checked_rem(1 << 32).unwrap()).unwrap();
        let accepted = wrapped >= at && u64::from(wrapped) <= u64::from(total).checked_add(1).unwrap();
        prop_assert_eq!(chunk_end(Span { at, size }, Total(total)), accepted.then_some(wrapped));
    }

    #[test]
    fn a_head_is_refused_when_any_word_is_wrong(size in 64u32..4096, word in prop_oneof![0usize..1, 5usize..7], change in 1u32..64) {
        let mut words = [u32::from_le_bytes(*b"DXBC"), 0, 0, 0, 0, 1, size, 2];
        prop_assert!(head(&words, size).is_some());
        let Some(slot) = words.get_mut(word) else { return Err(proptest::test_runner::TestCaseError::fail("語が無い")) };
        *slot ^= change;
        prop_assert_eq!(head(&words, size), None);
    }

    #[test]
    fn a_blob_is_refused_for_no_output_or_an_overflowing_size(size in number(), out in number()) {
        let refused = blob_refused(BlobAsk { size, out });
        let overflows = u64::from(size).checked_add(u64::from(BLOB_HEAD)).unwrap() > u64::from(u32::MAX);
        prop_assert_eq!(refused.is_some(), out == 0 || overflows);
        if out == 0 {
            prop_assert_eq!(refused, Some(INVALID_CALL));
        }
    }
}
