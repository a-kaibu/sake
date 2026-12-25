//! 問い合わせの進み方と答え。

use super::{Data, Progress, Query, creatable, size};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// Begin と End のどの列の後でも、答えは最後が End のときだけあり、時刻はその End の時の値。
    #[test]
    fn the_last_step_decides_the_answer(kind in 0u32..16, steps in vec(proptest::option::of(any::<u64>()), 0..6), flags in 0u32..4, len in 0u32..100, frequency in any::<u64>()) {
        let mut query = Query::new(kind, 0);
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
            prop_assert_eq!(query.data(flags, len, frequency), expected);
        }
    }
}

/// 種類ごとの大きさと、条件に使える種類と、描いた数を数える種類。
#[test]
fn each_kind_has_its_size() {
    let sizes = [4, 8, 8, 16, 88, 4, 16, 4, 16, 4, 16, 4, 16, 4, 16, 4];
    assert_eq!((0..16).map(size).collect::<Vec<_>>(), sizes.map(Some));
    assert_eq!([size(16), size(u32::MAX)], [None, None]);
    let kinds = |pick: fn(&Query) -> bool| (0..16).filter(|kind| pick(&Query::new(*kind, 0))).collect::<Vec<u32>>();
    assert_eq!(kinds(Query::predicate), [5, 7, 9, 11, 13, 15]);
    assert_eq!(kinds(|query| !query.counts()), [0, 2, 3]);
}

proptest! {
    /// 作れる説明は、ある種類と 4 までの文脈の種類で、旗は隠れの条件の手がかりだけ。
    #[test]
    fn only_the_occlusion_predicate_takes_a_hint(kind in 0u32..20, misc in 0u32..4, context in 0u32..8) {
        prop_assert_eq!(creatable(kind, misc, context), size(kind).is_some() && context < 5 && (misc == 0 || (misc, kind) == (1, 5)));
    }
}
