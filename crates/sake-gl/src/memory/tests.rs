use proptest::prelude::*;

use super::{Batches, Bits, Places, Twice, group_size, name_bytes, span_length};
use crate::pixel::Store;

proptest! {
    #[test]
    fn places_step_by_their_stride(start in any::<u32>(), stride in 0u32..64, index in any::<u32>(), offset in any::<u64>()) {
        let places = Places { start, stride };
        let exact = u64::from(start).saturating_add(u64::from(index).saturating_mul(u64::from(stride)));
        prop_assert_eq!(u64::from(places.at(index)), exact.rem_euclid(1 << 32));
        prop_assert_eq!(places.checked(index).map(u64::from), (exact < 1 << 32).then_some(exact));
        prop_assert_eq!(u64::from(places.wrapped(offset)), u64::from(start).saturating_add(offset.rem_euclid(1 << 32)).rem_euclid(1 << 32));
        prop_assert_eq!(u64::from(places.length(index)), u64::from(index).saturating_mul(u64::from(stride)).min(u64::from(u32::MAX)));
        prop_assert_eq!([Places::bytes(start).stride, Places::words(start).stride], [1, 4]);
    }

    #[test]
    fn faults_keep_whole_groups(start in any::<u32>(), stride in 0u32..16, reached in 0u32..1000, order in proptest::collection::vec(0u32..16, 0..5)) {
        let whole = Places { start, stride }.before(start.wrapping_add(reached));
        prop_assert!(whole <= reached && whole.checked_rem(stride).is_none_or(|rest| rest == 0));
        prop_assert!(stride == 0 || reached.saturating_sub(whole) < stride);
        prop_assert_eq!(group_size(&order), order.iter().max().map_or(0, |last| last.saturating_add(1)));
    }

    #[test]
    fn batches_cover_every_item(count in 0u32..10_000, size in 0u32..5000, first in 0u32..1000) {
        let mut next = 0;
        for batch in (Batches { count, size }).split() {
            prop_assert_eq!(batch.start, next);
            prop_assert!(batch.count >= 1 && batch.count <= size.max(1));
            let names = name_bytes(first, &batch);
            prop_assert_eq!(span_length(&batch.range(first)), batch.count);
            prop_assert_eq!(names.len(), usize::try_from(batch.count).unwrap().saturating_mul(4));
            prop_assert_eq!(&names[..4], &first.saturating_add(batch.start).to_le_bytes()[..]);
            next = batch.start.saturating_add(batch.count);
        }
        prop_assert_eq!(next, count);
        prop_assert_eq!([span_length(&(first..count)), span_length(&(count..first))], [count.saturating_sub(first), first.saturating_sub(count)]);
    }

    #[test]
    fn unfilled_bits_keep_the_held_byte(value in any::<u8>(), filled in any::<u8>(), held in any::<u8>()) {
        let bits = Twice { zeros: value & filled, ones: (value & filled) | !filled }.bits();
        prop_assert_eq!(bits, Bits { value: value & filled, kept: !filled });
        prop_assert_eq!(bits.over(held), (value & filled) | (held & !filled));
    }

    #[test]
    fn scattered_bits_are_gathered_back(bits in any::<u32>(), first in 0usize..8, lsb_first in any::<bool>()) {
        let store = Store { lsb_first, ..Store::START };
        let row = store.scattered(bits, first, 5);
        let bytes: Vec<u8> = row.iter().map(|bits| bits.value).collect();
        prop_assert_eq!(store.gathered(&bytes, first), bits);
        let written: u32 = row.iter().map(|bits| (!bits.kept).count_ones()).sum();
        prop_assert_eq!(written, 32);
    }
}
