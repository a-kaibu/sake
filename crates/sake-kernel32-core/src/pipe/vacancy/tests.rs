//! 名前の空きの決め方の試験: 名前のパイプの段階を並べ直してから数える。

use super::{Vacancy, judged};
use crate::pipe::link::Stage;
use proptest::prelude::*;

fn stage() -> impl Strategy<Value = Option<Stage>> {
    prop::sample::select(vec![None, Some(Stage::Listening), Some(Stage::Connected), Some(Stage::Closing), Some(Stage::Disconnected)])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn vacancy_matches_the_listing(stages in prop::collection::vec(stage(), 0..6)) {
        let named: Vec<Stage> = stages.iter().copied().flatten().collect();
        let expected = if named.is_empty() {
            Some(Vacancy::Missing)
        } else {
            named.contains(&Stage::Listening).then_some(Vacancy::Free)
        };
        prop_assert_eq!(judged(stages.into_iter()), expected);
    }
}
