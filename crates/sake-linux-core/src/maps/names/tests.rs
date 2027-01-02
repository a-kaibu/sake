use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn only_plain_names_are_accepted(bytes in prop::collection::vec(any::<u8>(), 0..100)) {
        // 別の数え方: 許す文字の一覧。
        let allowed: Vec<u8> = (b' '..=b'~').filter(|byte| !b"\\`$[]".contains(byte)).collect();
        let fits = bytes.len() <= 79 && bytes.iter().all(|byte| allowed.contains(byte));
        let name = AnonName::new(&bytes);
        prop_assert_eq!(name.as_ref().map(AnonName::bytes), fits.then_some(bytes.as_slice()));
    }

    #[test]
    fn names_match_a_table_of_every_address(steps in prop::collection::vec((0u64..24, 0u64..8, prop::option::of(0u8..3)), 0..12)) {
        let mut names = Names::default();
        let mut table: [Option<AnonName>; 32] = std::array::from_fn(|_| None);
        for (start, length, which) in steps {
            let range = start..start.saturating_add(length);
            let name = which.and_then(|which| AnonName::new(&[b'a'.saturating_add(which)]));
            names.set(&range, name.clone());
            for (at, slot) in (0u64..).zip(table.iter_mut()) {
                if range.contains(&at) {
                    *slot = name.clone();
                }
            }
        }
        let pieces = names.split(&(0..32));
        for (at, slot) in (0u64..).zip(table.iter()) {
            let found = pieces.iter().find(|(range, _)| range.contains(&at)).map(|(_, name)| name.clone());
            prop_assert_eq!(found, Some(slot.clone()));
        }
        // 同じ名前の隣り合う範囲は一つ。
        prop_assert!(pieces.windows(2).all(|pair| matches!(pair, [(_, a), (_, b)] if a != b)));
    }
}
