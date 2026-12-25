//! 標準の `BTreeMap`・`BTreeSet` を手本に、無作為な操作の列で答えを比べる。

use std::collections::BTreeMap as Model;
use std::collections::BTreeSet as ModelSet;
use std::hash::{Hash, Hasher};
use std::ops::Bound;

use proptest::prelude::*;
use sake_ordered::{BTreeMap, BTreeSet};

/// 一行を大きくして、少ない行でも区切りが何度も割れるようにする値。
type Wide = [u32; 40];

const fn wide(value: u32) -> Wide {
    [value; 40]
}

#[derive(Clone, Debug)]
enum Step {
    Insert(u8, u32),
    Remove(u8),
    Change(u8, u32),
    PopFirst,
    Retain(u8),
    Append(Vec<(u8, u32)>),
    /// 鍵で割り、真なら後ろの行を残す。
    Split(u8, bool),
    Clear,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = prop_oneof![
        12 => (any::<u8>(), any::<u32>()).prop_map(|(key, value)| Step::Insert(key, value)),
        6 => any::<u8>().prop_map(Step::Remove),
        3 => (any::<u8>(), any::<u32>()).prop_map(|(key, value)| Step::Change(key, value)),
        2 => Just(Step::PopFirst),
        1 => (2..9_u8).prop_map(Step::Retain),
        1 => prop::collection::vec(any::<(u8, u32)>(), 0..40).prop_map(Step::Append),
        1 => any::<(u8, bool)>().prop_map(|(key, after)| Step::Split(key, after)),
        1 => Just(Step::Clear),
    ];
    prop::collection::vec(step, 0..300)
}

fn bound() -> impl Strategy<Value = Bound<u8>> {
    prop_oneof![Just(Bound::Unbounded), any::<u8>().prop_map(Bound::Included), any::<u8>().prop_map(Bound::Excluded)]
}

/// 標準の表は、逆の範囲と、同じ鍵を両側で除く範囲で止まる。それらは空の範囲とみなす。
const fn empty_range(from: Bound<u8>, to: Bound<u8>) -> bool {
    match (from, to) {
        (Bound::Unbounded, _) | (_, Bound::Unbounded) => false,
        (Bound::Included(from), Bound::Included(to)) => from > to,
        (Bound::Included(from) | Bound::Excluded(from), Bound::Excluded(to)) | (Bound::Excluded(from), Bound::Included(to)) => from >= to,
    }
}

fn build(rows: &[(u8, u32)]) -> (BTreeMap<u8, Wide>, Model<u8, Wide>) {
    let rows = || rows.iter().map(|&(key, value)| (key, wide(value)));
    (rows().collect(), rows().collect())
}

/// 両側から `turns` の通りに取り出した列。
fn zigzag<T>(mut rows: impl DoubleEndedIterator<Item = T>, turns: &[bool]) -> Vec<T> {
    let mut out = Vec::new();
    for &back in turns.iter().cycle() {
        let Some(row) = (if back { rows.next_back() } else { rows.next() }) else { break };
        out.push(row);
    }
    assert!(rows.next().is_none() && rows.next_back().is_none());
    out
}

/// 印に渡されたバイトをそのまま覚える。
#[derive(Default)]
struct Fed(Vec<u8>);

impl Hasher for Fed {
    fn write(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    fn finish(&self) -> u64 {
        0
    }
}

fn digest(value: &impl Hash) -> Vec<u8> {
    let mut state = Fed::default();
    value.hash(&mut state);
    state.0
}

proptest! {
    #[test]
    fn random_operations_match_the_standard_map(steps in steps()) {
        let (mut ours, mut model) = (BTreeMap::default(), Model::new());
        for step in steps {
            match step {
                Step::Insert(key, value) => prop_assert_eq!(ours.insert(key, wide(value)), model.insert(key, wide(value))),
                Step::Remove(key) => prop_assert_eq!(ours.remove(&key), model.remove(&key)),
                Step::Change(key, value) => {
                    let (known, expected) = (ours.get_mut(&key), model.get_mut(&key));
                    prop_assert_eq!(&known, &expected);
                    if let (Some(known), Some(expected)) = (known, expected) {
                        *known = wide(value);
                        *expected = wide(value);
                    }
                }
                Step::PopFirst => prop_assert_eq!(ours.pop_first(), model.pop_first()),
                Step::Retain(by) => {
                    ours.retain(|key, value| { value[0] = value[0].wrapping_add(1); !key.is_multiple_of(by) });
                    model.retain(|key, value| { value[0] = value[0].wrapping_add(1); !key.is_multiple_of(by) });
                }
                Step::Append(rows) => {
                    let (mut more, mut expected) = build(&rows);
                    ours.append(&mut more);
                    model.append(&mut expected);
                    prop_assert!(more.is_empty());
                }
                Step::Split(key, after) => {
                    let (rest, expected) = (ours.split_off(&key), model.split_off(&key));
                    prop_assert!(rest.iter().eq(expected.iter()) && rest.len() == expected.len());
                    if after {
                        (ours, model) = (rest, expected);
                    }
                }
                Step::Clear => { ours.clear(); model.clear(); }
            }
            prop_assert_eq!((ours.len(), ours.is_empty()), (model.len(), model.is_empty()));
            prop_assert_eq!((ours.first_key_value(), ours.last_key_value()), (model.first_key_value(), model.last_key_value()));
            prop_assert!(ours.iter().eq(model.iter()));
        }
        prop_assert!(ours.keys().eq(model.keys()) && ours.values().eq(model.values()));
        for key in 0..=u8::MAX {
            prop_assert_eq!(ours.get(&key), model.get(&key));
            prop_assert_eq!(ours.get_key_value(&key), model.get_key_value(&key));
            prop_assert_eq!(ours.contains_key(&key), model.contains_key(&key));
        }
    }

    #[test]
    fn set_operations_match_the_standard_set(left in prop::collection::vec(any::<u8>(), 0..300), right in prop::collection::vec(any::<u8>(), 0..300)) {
        let (a, b): (BTreeSet<u8>, BTreeSet<u8>) = (left.iter().copied().collect(), right.iter().copied().collect());
        let (x, y): (ModelSet<u8>, ModelSet<u8>) = (left.into_iter().collect(), right.into_iter().collect());
        prop_assert!(a.difference(&b).eq(x.difference(&y)));
        prop_assert!(a.intersection(&b).eq(x.intersection(&y)));
        prop_assert!(a.union(&b).eq(x.union(&y)));
        prop_assert_eq!(a.is_disjoint(&b), x.is_disjoint(&y));
        let (mut a, mut x) = (a, x);
        a.extend(&b);
        x.extend(&y);
        prop_assert!(a.iter().eq(x.iter()));
    }

    #[test]
    fn entries_match_the_standard_map(rows in prop::collection::vec((any::<u8>(), any::<u32>(), 0..5_u8), 0..300)) {
        let (mut ours, mut model) = (BTreeMap::<u8, Vec<u32>>::new(), Model::<u8, Vec<u32>>::new());
        for (key, value, way) in rows {
            let (known, expected) = match way {
                0 => (ours.entry(key).or_insert(vec![value]), model.entry(key).or_insert(vec![value])),
                1 => (ours.entry(key).or_default(), model.entry(key).or_default()),
                2 => (ours.entry(key).or_insert_with(|| vec![value, value]), model.entry(key).or_insert_with(|| vec![value, value])),
                3 => (ours.entry(key).or_try_insert_with(|| Ok::<_, ()>(vec![value])).unwrap(), model.entry(key).or_insert_with(|| vec![value])),
                _ => {
                    // 断ると、有る行はそのまま返し、無ければ表を変えない。
                    let held = model.contains_key(&key);
                    prop_assert_eq!(ours.entry(key).or_try_insert_with(|| Err(())).is_ok(), held);
                    prop_assert!(ours.iter().eq(model.iter()));
                    continue;
                }
            };
            prop_assert_eq!(&known, &expected);
            known.push(value);
            expected.push(value);
            prop_assert!(ours.iter().eq(model.iter()));
        }
    }

    #[test]
    fn ranges_match_the_standard_map(rows in prop::collection::vec(any::<(u8, u32)>(), 0..300), from in bound(), to in bound(), turns in prop::collection::vec(any::<bool>(), 1..9)) {
        let (mut ours, mut model) = build(&rows);
        if empty_range(from, to) {
            prop_assert_eq!(ours.range((from, to)).next(), None);
            prop_assert!(ours.range_mut((from, to)).next().is_none());
        } else {
            prop_assert_eq!(zigzag(ours.range((from, to)), &turns), zigzag(model.range((from, to)), &turns));
            for (row, expected) in zigzag(ours.range_mut((from, to)), &turns).into_iter().zip(zigzag(model.range_mut((from, to)), &turns)) {
                prop_assert_eq!(row.0, expected.0);
                row.1[0] = !row.1[0];
                expected.1[0] = !expected.1[0];
            }
            prop_assert!(ours.iter().eq(model.iter()));
        }
    }

    #[test]
    fn iterators_go_both_ways(rows in prop::collection::vec(any::<(u8, u32)>(), 0..300), turns in prop::collection::vec(any::<bool>(), 1..9)) {
        let (mut ours, mut model) = build(&rows);
        prop_assert_eq!(zigzag((&ours).into_iter(), &turns), zigzag(model.iter(), &turns));
        prop_assert_eq!(zigzag((&mut ours).into_iter(), &turns), zigzag(model.iter_mut(), &turns));
        prop_assert_eq!(zigzag(ours.values_mut(), &turns), zigzag(model.values_mut(), &turns));
        prop_assert_eq!(zigzag(ours.clone().into_keys(), &turns), zigzag(model.clone().into_keys(), &turns));
        prop_assert_eq!(zigzag(ours.clone().into_values(), &turns), zigzag(model.clone().into_values(), &turns));
        // 見積もりは残りの数を挟み、写した反復子は元と別に進む。
        let mut rest = ours.iter();
        for left in (0..=model.len()).rev() {
            let (least, most) = rest.size_hint();
            prop_assert!(least <= left && most.is_none_or(|most| most == least && most == left));
            prop_assert_eq!(rest.clone().count(), left);
            rest.next();
        }
        let set: BTreeSet<u8> = ours.keys().copied().collect();
        prop_assert!(set.iter().size_hint().0 <= set.len());
        prop_assert_eq!((ours.iter_mut().size_hint().0 <= model.len(), ours.clone().into_iter().size_hint().0 <= model.len()), (true, true));
        prop_assert_eq!(zigzag(ours.into_iter(), &turns), zigzag(model.into_iter(), &turns));
    }

    #[test]
    fn random_operations_match_the_standard_set(steps in prop::collection::vec((0..12_u8, any::<u16>()), 0..3000), from in any::<u16>(), to in any::<u16>()) {
        let (mut ours, mut model) = (BTreeSet::default(), ModelSet::new());
        for (step, key) in steps {
            let key = key % 1500;
            match step {
                0..3 => prop_assert_eq!(ours.remove(&key), model.remove(&key)),
                3 => prop_assert_eq!(ours.pop_first(), model.pop_first()),
                _ => prop_assert_eq!(ours.insert(key), model.insert(key)),
            }
            let (half, model_half): (BTreeSet<_>, ModelSet<_>) = (ours.iter().copied().step_by(2).collect(), model.iter().copied().step_by(2).collect());
            prop_assert_eq!((half.is_subset(&ours), ours.is_subset(&half)), (model_half.is_subset(&model), model.is_subset(&model_half)));
            prop_assert_eq!((ours.len(), ours.is_empty(), ours.first(), ours.last(), ours.contains(&key)), (model.len(), model.is_empty(), model.first(), model.last(), model.contains(&key)));
        }
        let (from, to) = (from.min(to) % 1500, from.max(to) % 1500);
        if from <= to {
            prop_assert!(ours.range(from..to).rev().eq(model.range(from..to).rev()));
        }
        ours.retain(|key| key % 3 == 0);
        model.retain(|key| key % 3 == 0);
        prop_assert!(ours.iter().eq(model.iter()) && (&ours).into_iter().rev().eq(model.iter().rev()));
        let (mut rest, expected) = (ours.split_off(&from), model.split_off(&from));
        prop_assert!(rest.iter().eq(expected.iter()) && ours.iter().eq(model.iter()));
        ours.append(&mut rest);
        prop_assert!(rest.is_empty() && ours.len() == model.len().strict_add(expected.len()));
        model.extend(expected);
        prop_assert!(ours.clone().into_iter().eq(model));
        ours.clear();
        prop_assert!(ours.is_empty());
    }

    #[test]
    fn equality_order_and_text_match_the_standard_map(rows in prop::collection::vec((0..6_u8, 0..3_u32), 0..6), others in prop::collection::vec((0..6_u8, 0..3_u32), 0..6)) {
        let ours = |rows: &[(u8, u32)]| rows.iter().copied().collect::<BTreeMap<_, _>>();
        let model = |rows: &[(u8, u32)]| rows.iter().copied().collect::<Model<_, _>>();
        let ((a, b), (x, y)) = ((ours(&rows), ours(&others)), (model(&rows), model(&others)));
        prop_assert_eq!((a == b, a.cmp(&b), a.partial_cmp(&b)), (x == y, x.cmp(&y), x.partial_cmp(&y)));
        prop_assert_eq!(digest(&a) == digest(&b), x == y);
        prop_assert_eq!((format!("{a:?}"), format!("{a:#?}")), (format!("{x:?}"), format!("{x:#?}")));
        let set = BTreeSet::from([3_u8, 1, 3]);
        prop_assert_eq!(format!("{set:?}"), "{1, 3}");
        prop_assert_eq!(BTreeMap::from([(2_u8, 'a'), (1, 'b'), (2, 'c')]), [(1, 'b'), (2, 'c')].into_iter().collect());
    }
}

/// 同じ行でも入れた順で区切りの切れ目は違う。等しさと印は切れ目によらない。
#[test]
fn equality_does_not_see_the_chunks() {
    let up: BTreeMap<u32, Wide> = (0..500).map(|key| (key, wide(key))).collect();
    let down: BTreeMap<u32, Wide> = (0..500).rev().map(|key| (key, wide(key))).collect();
    assert_eq!(up, down);
    assert_eq!(digest(&up), digest(&down));
}

/// 十万行の表で、真ん中を消し続けても一回の手間が表の大きさに比例しない (比較と移動の数でなく、終わることで確かめる)。
#[test]
fn a_large_map_keeps_its_answers() {
    let mut ours: BTreeMap<u32, u32> = (0..100_000_u32).map(|key| (key.wrapping_mul(0x9E37_79B1), key)).collect();
    let mut model: Model<u32, u32> = (0..100_000_u32).map(|key| (key.wrapping_mul(0x9E37_79B1), key)).collect();
    for key in (0..100_000_u32).filter(|key| key % 5 != 0) {
        let key = key.wrapping_mul(0x9E37_79B1);
        assert_eq!(ours.remove(&key), model.remove(&key));
    }
    assert!(ours.iter().eq(model.iter()));
}
