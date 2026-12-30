//! 基準の単位の性質の試験。

use super::{Overhang, base_across, total};
use proptest::prelude::*;

proptest! {
    /// 和は各送り幅の和で、基準の単位の幅は 52 字の平均を四捨五入した値であること。
    #[test]
    fn the_base_width_rounds_the_average(advances in proptest::collection::vec(0i32..4000, 52)) {
        let sum: i64 = advances.iter().map(|advance| i64::from(*advance)).sum();
        prop_assert_eq!(total(&advances), sum);
        prop_assert_eq!(base_across(sum), (sum.div_euclid(26).saturating_add(1)).div_euclid(2));
    }

    /// 余白は、はみ出しが半分以上のときだけ半分であること。
    #[test]
    fn the_edit_margin_is_half_when_the_overhang_reaches_it(over in 0i32..1000, across in 0i32..1000) {
        let half = across.div_euclid(2);
        prop_assert_eq!(Overhang { over, across }.margin(), (over >= half).then_some(half));
    }
}
