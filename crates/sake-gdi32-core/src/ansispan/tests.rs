//! NULL の DC の答えと、最初の測り方。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Extent, Hdc};
use sake_winapi::guest::Va;

use super::{Measured, get_text_extent_ex_point_a, get_text_extent_point32_a};
use crate::lettering::tests::asked;

proptest! {
    /// NULL の DC はどちらも FALSE。
    #[test]
    fn a_null_dc_measures_nothing(live in 1u32..) {
        prop_assert_eq!(asked(live, |lent| get_text_extent_point32_a(lent, (Hdc(0), Va::new(0), DataLength(0), Va::new(0)))), Some(0));
        prop_assert_eq!(asked(live, |lent| get_text_extent_ex_point_a(lent, (Hdc(0), Va::new(0), DataLength(0), Extent(0), Va::new(0), Va::new(0), Va::new(0)))), Some(0));
    }

    /// 初めての測り方はいつも最後のエラーを 0 にする。
    #[test]
    fn the_first_measure_always_clears(one: bool, other: bool) {
        let mut texts = Measured::default();
        prop_assert!(texts.clears_error(one));
        prop_assert_eq!(texts.clears_error(other), !other);
    }
}
