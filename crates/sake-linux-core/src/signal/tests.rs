//! シグナルの番号の性質。

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn numbers_are_from_1_to_64(number in prop_oneof![0..70_u32, any::<u32>()]) {
        match Signal::numbered(number) {
            Some(signal) => {
                prop_assert_eq!(u32::from(signal.number()), number);
                prop_assert!((1..=64).contains(&number));
                prop_assert_eq!(signal.bit().count_ones(), 1);
                prop_assert_eq!(u64::from(signal.bit().trailing_zeros()).checked_add(1), Some(number.into()));
            }
            None => prop_assert!(!(1..=64).contains(&number)),
        }
    }
}

/// signal(7) の既定の動作の表。
#[test]
fn default_actions_follow_the_table() {
    let with = |wanted| (1..=64).filter(|number| Signal::numbered(*number).is_some_and(|signal| signal.default_action() == wanted)).collect::<Vec<u32>>();
    assert_eq!(with(DefaultAction::Ignored), [17, 18, 23, 28]);
    assert_eq!(with(DefaultAction::Stops), [19, 20, 21, 22]);
    assert_eq!(with(DefaultAction::Ends).len(), 56);
}
