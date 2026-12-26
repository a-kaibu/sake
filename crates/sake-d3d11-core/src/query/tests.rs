//! 問い合わせの進み方と答え。

use super::{Ask, Asked, Data, Progress, Query, creatable, creatable10, known_counter10, predicable10, size, size10};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// Begin と End のどの列の後でも、答えは最後が End のときだけあり、時刻はその End の時の値。
    #[test]
    fn the_last_step_decides_the_answer(kind in 0u32..16, steps in vec(proptest::option::of(any::<u64>()), 0..6), flags in 0u32..4, len in 0u32..100, frequency in any::<u64>()) {
        let mut query = Query::new(Asked { kind, misc: 0 });
        for step in &steps {
            query.advance(step.map_or(Progress::Open, Progress::Ended));
        }
        let own = size(kind).expect("ある種類");
        for len in [len, 0, own] {
            let expected = if flags > 1 || ![0, own].contains(&len) {
                Data::Bad
            } else if let Some(Some(ended)) = steps.last() {
                // 途切れの答えは、周波数と、0 の印の一語。
                Data::Ready(match kind {
                    0 => vec![1, 0, 0, 0],
                    2 => ended.to_le_bytes().to_vec(),
                    3 => [frequency.to_le_bytes().as_slice(), &[0; 4]].concat(),
                    _ => vec![0; usize::try_from(own).expect("小さな数")],
                })
            } else {
                Data::Unready
            };
            prop_assert_eq!(query.data(Ask { flags, len }, frequency, false), expected);
        }
    }
}

/// 種類ごとの大きさと、条件に使える種類と、描いた数を数える種類。
#[test]
fn each_kind_has_its_size() {
    let sizes = [4, 8, 8, 16, 88, 4, 16, 4, 16, 4, 16, 4, 16, 4, 16, 4];
    assert_eq!((0..16).map(size).collect::<Vec<_>>(), sizes.map(Some));
    assert_eq!([size(16), size(u32::MAX)], [None, None]);
    let kinds = |pick: fn(&Query) -> bool| (0..16).filter(|kind| pick(&Query::new(Asked { kind: *kind, misc: 0 }))).collect::<Vec<u32>>();
    assert_eq!(kinds(Query::predicate), [5, 7, 9, 11, 13, 15]);
    assert_eq!(kinds(|query| !query.counts()), [0, 2, 3]);
}

proptest! {
    /// 作れる説明は、ある種類と 4 までの文脈の種類で、旗は隠れの条件の手がかりだけ。
    #[test]
    fn only_the_occlusion_predicate_takes_a_hint(kind in 0u32..20, misc in 0u32..4, context in 0u32..8) {
        prop_assert_eq!(creatable(Asked { kind, misc }, context), size(kind).is_some() && context < 5 && (misc == 0 || (misc, kind) == (1, 5)));
    }
}

/// D3D10 の問い合わせは 8 種で、流れの数の答えだけが 64 バイト。条件は隠れとあふれ、手がかりは隠れだけ (guest/d3d10objects.golden)。
#[test]
fn direct3d_10_has_its_own_queries() {
    let sizes = [4, 8, 8, 16, 64, 4, 16, 4];
    assert_eq!((0..8).map(size10).collect::<Vec<_>>(), sizes.map(Some));
    assert_eq!([size10(8), size10(15)], [None, None]);
    let made = |misc| (0..16).filter(|kind| creatable10(Asked { kind: *kind, misc })).collect::<Vec<u32>>();
    assert_eq!([made(0), made(1), made(2)], [(0..8).collect(), vec![5], vec![]]);
    let predicates = |misc| (0..16).filter(|kind| predicable10(Asked { kind: *kind, misc })).collect::<Vec<u32>>();
    assert_eq!([predicates(0), predicates(1)], [vec![5, 7], vec![5]]);
    assert_eq!([17, 18, u32::MAX].map(known_counter10), [true, false, false]);
}

/// 条件の手がかりの旗のある問い合わせは、End の後でも答えを持たない。
#[test]
fn a_hinted_predicate_has_no_data() {
    let mut query = Query::new(Asked { kind: 5, misc: 1 });
    query.advance(Progress::Ended(0));
    assert_eq!([query.data(Ask { flags: 0, len: 4 }, 1, false), query.data(Ask { flags: 0, len: 0 }, 1, true)], [Data::Bad, Data::Bad]);
}

proptest! {
    #[test]
    fn direct3d_10_queries_are_a_part_of_the_later_ones(kind in 0u32..20, misc in 0u32..4, counter in any::<u32>()) {
        prop_assert_eq!(size10(kind).is_some(), kind <= 7);
        prop_assert_eq!(creatable10(Asked { kind, misc }), kind <= 7 && (misc == 0 || (misc == 1 && kind == 5)));
        prop_assert_eq!(predicable10(Asked { kind, misc }), creatable10(Asked { kind, misc }) && (kind == 5 || kind == 7));
        prop_assert_eq!(known_counter10(counter), counter < 18);
        let query = Query::new(Asked { kind, misc });
        prop_assert_eq!(query.predicate(), kind % 2 == 1 && (5..=15).contains(&kind));
    }
}
