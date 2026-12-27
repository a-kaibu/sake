//! InitCommonControlsEx の決め方の性質。

use super::{Asked, Decision, decide};
use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

/// 種類のビットを 1 つか 2 つと、どの値も。
fn classes() -> impl Strategy<Value = u32> {
    prop_oneof![(0u32..32).prop_map(|bit| 1 << bit), (0u32..32, 0u32..32).prop_map(|(a, b)| 1 << a | 1 << b), any::<u32>()]
}

/// ビット `from` から `to` (含む) の立つものがあるか。
fn any_bit(value: u32, from: u32, to: u32) -> bool {
    (from..=to).any(|bit| value & 1 << bit != 0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_run_of_registrations_keeps_every_class(calls in proptest::collection::vec((prop_oneof![7u32..10, any::<u32>()], classes()), 0..12)) {
        // 登録した種類の集まりを一つずつ持つ小さなモデルと比べる。
        let (mut registered, mut model) = (0u32, Vec::<u32>::new());
        for (size, classes) in calls {
            let again: Vec<u32> = (0..32).filter(|bit| classes & 1 << bit != 0 && model.contains(bit)).collect();
            match decide(Asked { size, classes }, registered) {
                Decision::Refuse => prop_assert!(size != 8 || any_bit(classes, 14, 30)),
                Decision::Unmeasured => prop_assert!(size == 8 && again.iter().any(|&bit| (8..=13).contains(&bit))),
                Decision::Register { registered: after, again: told } => {
                    prop_assert!(size == 8 && !any_bit(classes, 14, 30));
                    prop_assert!(!again.iter().any(|&bit| (8..=13).contains(&bit)));
                    prop_assert_eq!(told, again.iter().any(|&bit| bit < 8));
                    model.extend((0..32).filter(|bit| classes & 1 << bit != 0 && !again.contains(bit)));
                    registered = after;
                }
            }
            prop_assert_eq!(registered, model.iter().fold(0u32, |sum, bit| sum | 1 << bit));
        }
    }
}

#[test]
fn a_second_registration_is_sorted_by_its_bit() {
    for bit in 0..14 {
        let one = 1 << bit;
        let expected = if bit < 8 { Decision::Register { registered: one, again: true } } else { Decision::Unmeasured };
        assert_eq!(decide(Asked { size: 8, classes: one }, one), expected, "bit {bit}");
    }
}
