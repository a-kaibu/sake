//! 乱数の呼び出しの列を、素直なモデルと同じ順に当てる。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Objects, Receiver};

#[derive(Clone, Debug)]
enum Step {
    Create(u64),
    Retain(u64),
    Release(u64),
    Autorelease(u64),
    Free(u64),
    Push,
    /// 開いている印の番号。
    Pop(usize),
    Destructor(u64),
}

fn step() -> impl Strategy<Value = Step> {
    let at = 1_u64..5;
    prop_oneof![
        at.clone().prop_map(Step::Create),
        at.clone().prop_map(Step::Retain),
        at.clone().prop_map(Step::Release),
        at.clone().prop_map(Step::Autorelease),
        at.clone().prop_map(Step::Free),
        Just(Step::Push),
        (0_usize..4).prop_map(Step::Pop),
        at.prop_map(Step::Destructor),
    ]
}

/// クラス 3・2・1 の順に上がり、3 と 1 が片付けを持つ。
fn find(from: u64) -> Option<(u64, Option<u64>)> {
    if from >= 2 { Some((300, Some(1))) } else { Some((100, None)) }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn counts_match_the_model(steps in prop::collection::vec(step(), 0..60)) {
        let mut objects = Objects::default();
        let mut counts = BTreeMap::new();
        let mut dying: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        let mut pools: Vec<Vec<u64>> = vec![Vec::new()];
        let mut tokens = Vec::new();
        for step in steps {
            match step {
                Step::Create(at) => {
                    // (生きているか片付けているものの番地は、確保が返さない)
                    if counts.contains_key(&at) || dying.contains_key(&at) {
                        continue;
                    }
                    objects.create(at);
                    counts.insert(at, 1_u64);
                }
                Step::Retain(at) => {
                    objects.retain(at);
                    if let Some(count) = counts.get_mut(&at) {
                        *count = count.saturating_add(1);
                    }
                }
                Step::Release(at) => {
                    let last = counts.get(&at) == Some(&1);
                    if last {
                        counts.remove(&at);
                        dying.insert(at, vec![300, 100]);
                    } else if let Some(count) = counts.get_mut(&at) {
                        *count = count.saturating_sub(1);
                    }
                    prop_assert_eq!(objects.release(Receiver { at, class: 3 }), last);
                }
                Step::Autorelease(at) => {
                    objects.autorelease(at);
                    pools.last_mut().unwrap().push(at);
                }
                Step::Free(at) => {
                    let alive = counts.remove(&at).is_some();
                    let gone = dying.remove(&at).is_some();
                    prop_assert_eq!(objects.free(at), alive || gone);
                }
                Step::Push => {
                    tokens.push(objects.push());
                    pools.push(Vec::new());
                }
                Step::Pop(which) => {
                    let Some(index) = which.checked_rem(tokens.len()) else { continue };
                    let token = tokens[index];
                    let closed: Vec<u64> = pools.split_off(index.saturating_add(1)).concat();
                    let mut popped = Vec::new();
                    while let Some(at) = objects.pop(token) {
                        popped.push(at);
                    }
                    popped.reverse();
                    prop_assert_eq!(popped, closed);
                    tokens.truncate(index);
                }
                Step::Destructor(at) => {
                    let expected = dying.get_mut(&at).filter(|left| !left.is_empty()).map(|left| left.remove(0));
                    prop_assert_eq!(objects.destructor(at, find), expected);
                }
            }
        }
    }
}
