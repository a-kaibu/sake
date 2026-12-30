use proptest::prelude::*;

use super::{Backs, Flip};
use crate::d3d9::image::Pixels;
use sake_winapi::guest::Va;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 裏の面は 0 番から順に並び、1 番からは回す連なりに入る。
    #[test]
    fn the_backs_are_listed_in_order(first in any::<u32>(), later in prop::collection::vec(any::<u32>(), 0..3)) {
        let flip = (!later.is_empty()).then(|| Flip { later: later.clone(), front: Pixels::Guest(Va::new(0)) });
        let backs = Backs { first, flip };
        prop_assert_eq!(backs.later(), later.as_slice());
        let mut all = vec![first];
        all.extend(later);
        prop_assert_eq!(backs.all(), all);
    }
}
