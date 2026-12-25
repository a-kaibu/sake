//! 束の性質の試験。呼び出しの列を、素直な表の模型に同じ順に当てて比べる。

use std::collections::BTreeMap;

use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{Batches, FIRST_HANDLE, one_parent};

/// 一つの呼び出し。束は、これまでに作った数より少し先の番号まで選ぶ。
#[derive(Clone, Copy, Debug)]
enum Call {
    Begin,
    Add(u32, u8),
    End(u32),
}

fn handle() -> impl Strategy<Value = u32> {
    prop_oneof![(0u32..6).prop_map(|at| FIRST_HANDLE.saturating_add(at)), any::<u32>()]
}

fn call() -> impl Strategy<Value = Call> {
    prop_oneof![proptest::strategy::Just(Call::Begin), (handle(), any::<u8>()).prop_map(|(at, entry)| Call::Add(at, entry)), handle().prop_map(Call::End)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn batches_answer_like_a_model(calls in proptest::collection::vec(call(), 0..40)) {
        let mut batches = Batches::default();
        let mut model: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        let mut given = Vec::new();
        for call in calls {
            match call {
                Call::Begin => {
                    let at = batches.begin();
                    prop_assert!(at.is_some_and(|at| !given.contains(&at)));
                    given.extend(at);
                    model.extend(at.map(|at| (at, Vec::new())));
                }
                Call::Add(at, entry) => {
                    let known = model.get_mut(&at).map(|entries| entries.push(entry));
                    prop_assert_eq!(batches.add(at, entry), known.is_some());
                }
                Call::End(at) => prop_assert_eq!(batches.end(at), model.remove(&at)),
            }
            for at in &given {
                prop_assert_eq!(batches.is_open(*at), model.contains_key(at));
            }
        }
    }

    #[test]
    fn siblings_share_one_parent(parents in proptest::collection::vec(proptest::option::of(0u8..3), 0..6)) {
        let distinct: std::collections::BTreeSet<_> = parents.iter().collect();
        prop_assert_eq!(one_parent(parents.iter()), distinct.len() <= 1);
    }
}
