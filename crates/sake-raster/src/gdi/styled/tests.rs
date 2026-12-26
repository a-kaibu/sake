//! 利用者の模様の長さの性質。

use super::{USER_RUNS, UserRuns};
use proptest::prelude::*;

fn lengths() -> impl Strategy<Value = Vec<u32>> {
    proptest::collection::vec(prop_oneof![0u32..20, any::<u32>()], 0..20)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 受け付けるのは 1 個から 16 個の、負でなく全部は 0 でない長さで、そのまま読める。
    #[test]
    fn the_runs_are_the_given_lengths(given in lengths()) {
        let taken = (1..=USER_RUNS).contains(&given.len()) && given.iter().all(|&length| i32::try_from(length).is_ok()) && given.iter().any(|&length| length != 0);
        let runs = UserRuns::new(&given);
        prop_assert_eq!(runs.is_some(), taken);
        if let Some(runs) = runs {
            prop_assert_eq!(runs.given(), given.as_slice());
        }
    }

    /// 一周は偶数個で、奇数の並びは二度繰り返し、どの長さも倍率を掛けたもの。
    #[test]
    fn an_odd_cycle_is_doubled(given in proptest::collection::vec(1u32..100, 1..=USER_RUNS), unit in 0u64..100) {
        let runs = UserRuns::new(&given);
        let cycle = runs.map(|runs| runs.cycle(unit));
        let mut expected: Vec<u64> = given.iter().map(|&length| u64::from(length).saturating_mul(unit)).collect();
        if given.len() % 2 == 1 {
            expected.extend_from_within(..);
        }
        prop_assert_eq!(cycle, Some(expected));
    }
}

#[test]
fn a_pen_without_a_style_has_no_runs() {
    assert!(UserRuns::NONE.given().is_empty());
    assert!(UserRuns::NONE.cycle(3).is_empty());
}
