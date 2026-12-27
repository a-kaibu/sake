//! SAFEARRAY の大きさと添字の性質。広い整数で一つずつ数える明らかなやり方と比べる。

use proptest::prelude::*;

use super::{Data, Resize, Bound, Redim, place, redim, size};

/// 要素の大きさ (配列の要素になる型の大きさ)。
fn element() -> impl Strategy<Value = u32> {
    proptest::sample::select(vec![1u32, 2, 4, 8, 16])
}

/// 小さい次元と端の次元を混ぜる。
fn bound() -> impl Strategy<Value = Bound> {
    let count = prop_oneof![0u32..5, any::<u32>()];
    let low = prop_oneof![-3i32..4, Just(i32::MIN), Just(i32::MAX - 2), any::<i32>()];
    (count, low).prop_map(|(count, low)| Bound { count, low })
}

/// 全ての要素の置き場所を、左の次元の添字を一番速く進めて数える。`bounds` は左の次元から。
fn every_index(bounds: &[Bound]) -> Vec<Vec<i32>> {
    bounds.iter().fold(vec![Vec::new()], |rows, bound| {
        (0..bound.count)
            .flat_map(|step| {
                rows.iter().map(move |row| {
                    let mut row = row.clone();
                    row.push(bound.low.saturating_add_unsigned(step));
                    row
                })
            })
            .collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, ..ProptestConfig::default() })]

    #[test]
    fn the_size_is_the_product_until_it_leaves_32_bits(element in element(), bounds in proptest::collection::vec(bound(), 0..5)) {
        let mut wide = Some(u64::from(element));
        for bound in &bounds {
            wide = wide.and_then(|bytes| bytes.checked_mul(bound.count.into())).filter(|&bytes| u32::try_from(bytes).is_ok());
        }
        prop_assert_eq!(size(element, &bounds).map(u64::from), wide);
    }

    /// 左の次元ほど速く進む順に数えた n 番目の要素は、n 掛ける要素の大きさの位置に在る。
    #[test]
    fn every_element_has_its_own_place(element in element(), dims in proptest::collection::vec((1u32..4, -3i32..4), 1..4)) {
        let left: Vec<Bound> = dims.iter().map(|&(count, low)| Bound { count, low }).collect();
        let stored: Vec<Bound> = left.iter().rev().copied().collect();
        for (at, indices) in every_index(&left).iter().enumerate() {
            let expected = u32::try_from(at).ok().and_then(|at| at.checked_mul(element));
            prop_assert_eq!(place(element, &stored, indices), expected);
        }
    }

    #[test]
    fn an_index_outside_any_bound_has_no_place(element in element(), dims in proptest::collection::vec((1u32..4, -3i32..4), 1..4), at in any::<prop::sample::Index>(), beyond in 1u32..4, under in any::<bool>()) {
        let left: Vec<Bound> = dims.iter().map(|&(count, low)| Bound { count, low }).collect();
        let stored: Vec<Bound> = left.iter().rev().copied().collect();
        let mut indices: Vec<i32> = left.iter().map(|bound| bound.low).collect();
        let at = at.index(indices.len());
        if let (Some(index), Some(bound)) = (indices.get_mut(at), left.get(at)) {
            *index = if under { bound.low.saturating_sub_unsigned(beyond) } else { bound.low.saturating_add_unsigned(bound.count.saturating_add(beyond).saturating_sub(1)) };
        }
        prop_assert_eq!(place(element, &stored, &indices), None);
    }

    /// 作り直しは、要る大きさが今の置き場所に収まる時だけ範囲を書き換えるだけで済ませる。
    #[test]
    fn redim_keeps_only_what_fits(data in prop::sample::select(vec![Data::Absent, Data::Beside, Data::Apart]), old in prop_oneof![0u32..4, any::<u32>()], new in prop_oneof![0u32..4, any::<u32>()]) {
        match redim(data, Resize { old, new }) {
            Redim::Keep => prop_assert!((data == Data::Absent && old == 0 && new == 0) || (data == Data::Beside && new <= old)),
            Redim::Missing => prop_assert!(data == Data::Absent && old != 0),
            Redim::Move => {
                let moves = match data {
                    Data::Absent => old == 0 && new != 0,
                    Data::Beside => new > old,
                    Data::Apart => true,
                };
                prop_assert!(moves);
            }
        }
    }
}
