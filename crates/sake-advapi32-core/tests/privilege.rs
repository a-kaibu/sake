//! 特権の名前と番号の試験。

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_advapi32_core::privilege::{Change, NAMES, adjusted, held, number};

    proptest! {
        #[test]
        fn every_name_has_its_number(at in 0..NAMES.len(), upper in any::<bool>()) {
            let name = NAMES[at];
            let written: Vec<u16> = if upper { name.to_ascii_uppercase() } else { name.to_ascii_lowercase() }.encode_utf16().collect();
            prop_assert_eq!(number(&written), at.checked_add(2).and_then(|luid| u32::try_from(luid).ok()));
            prop_assert_eq!(number(&written[1..]), None);
        }

        #[test]
        fn a_limited_token_holds_five(given in any::<u32>()) {
            prop_assert_eq!(held(given, false), Some([19, 23, 25, 33, 34].contains(&given)));
            prop_assert_eq!(held(given, true), (given == 23).then_some(true));
        }

        #[test]
        fn a_limited_token_has_all_only_when_every_one_is_held(numbers in proptest::collection::vec(0u32..40, 0..8), high in 0u32..2) {
            let changes: Vec<Change> = numbers.iter().map(|&low| Change { low, high, attributes: 2 }).collect();
            let every = numbers.iter().all(|&number| high == 0 && held(number, false) == Some(true));
            prop_assert_eq!(adjusted(&changes, false), Some(every));
        }
    }
}
