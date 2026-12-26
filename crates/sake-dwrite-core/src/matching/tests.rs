use super::{Candidate, Shape, ranking, survivor};
use proptest::prelude::*;

/// 表にありうる形。
fn any_shape() -> impl Strategy<Value = Shape> {
    (1..10_i32, 1..10_i32, 0..3_i32).prop_map(|(weight, stretch, style)| Shape { weight: weight.strict_mul(100), stretch, style })
}

/// 任意の候補の並び。
fn any_candidates(held: impl Strategy<Value = Option<bool>>) -> impl Strategy<Value = Vec<Candidate>> {
    proptest::collection::vec((any_shape(), held).prop_map(|(shape, held)| Candidate { shape, held }), 0..8)
}

proptest! {
    /// 分からない書体が無ければ決まり、選ぶのは選んでよい書体だけで、一つでもあれば何かを選ぶ。
    #[test]
    fn a_known_set_always_decides(candidates in any_candidates(any::<bool>().prop_map(Some)), wanted in any_shape(), slanted: bool) {
        let chosen = survivor(&candidates, wanted, slanted);
        prop_assert!(chosen.is_ok());
        let chosen = chosen.unwrap_or_default();
        prop_assert_eq!(chosen.is_some(), candidates.iter().any(|candidate| candidate.held == Some(true)));
        if let Some(chosen) = chosen {
            prop_assert_eq!(candidates.get(chosen.at).and_then(|candidate| candidate.held), Some(true));
        }
    }

    /// 分からない書体があっても、決まった答えは、分からない書体を全て入れても全て除いても同じ。
    #[test]
    fn an_unknown_face_matters_only_when_the_answer_depends_on_it(candidates in any_candidates(proptest::option::of(any::<bool>())), wanted in any_shape(), slanted: bool) {
        if let Ok(chosen) = survivor(&candidates, wanted, slanted) {
            for assumed in [false, true] {
                let known: Vec<_> = candidates.iter().map(|candidate| Candidate { held: candidate.held.or(Some(assumed)), ..*candidate }).collect();
                prop_assert_eq!(survivor(&known, wanted, slanted), Ok(chosen));
            }
        }
    }

    /// 並べた結果は、どの書体も一度ずつ、その書体に模倣を足した形。
    #[test]
    fn every_face_is_ranked_once(shapes in proptest::collection::vec(any_shape(), 0..40), wanted in any_shape()) {
        let ranked = ranking(&shapes, wanted);
        prop_assert!(ranked.iter().all(|chosen| shapes.get(chosen.at).is_some_and(|shape| shape.drawn(wanted) == chosen.drawn)));
        let mut places: Vec<_> = ranked.iter().map(|chosen| chosen.at).collect();
        places.sort_unstable();
        prop_assert_eq!(places, (0..shapes.len()).collect::<Vec<_>>());
    }
}
