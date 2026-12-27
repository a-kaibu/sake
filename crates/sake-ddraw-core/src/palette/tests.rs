use super::*;
use proptest::prelude::*;

proptest! {
    #[test]
    fn a_table_is_four_bytes_a_color(count in any::<u32>(), indexed in any::<bool>()) {
        let made = Made { caps: 0, colors: 256, indexed };
        let expected = if indexed { Some(u64::from(count)) } else { Some(u64::from(count).saturating_mul(4)) };
        let expected = expected.filter(|bytes| u32::try_from(*bytes).is_ok());
        prop_assert_eq!(table_bytes(made, count).map(u64::from), expected);
    }

    #[test]
    fn reserved_ends_become_black_and_white(caps in any::<u32>(), given in proptest::collection::vec(any::<[u8; 4]>(), 0..8)) {
        let mut table = given.clone();
        reserve_ends(caps, &mut table);
        let reserved = !writes(caps, Entry(0));
        for (at, (before, after)) in given.iter().zip(&table).enumerate() {
            let [.., flags] = *before;
            let first = reserved && at == 0;
            let last = reserved && at.checked_add(1) == Some(given.len());
            let expected = if last { [0xFF, 0xFF, 0xFF, flags] } else if first { [0, 0, 0, flags] } else { *before };
            prop_assert_eq!(*after, expected);
        }
    }
}
