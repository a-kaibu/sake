//! 版の比べの性質。

use proptest::prelude::*;

use super::{BUILD, BUILT, GREATER_EQUAL, Halves, MAJOR, MINOR, Requested, Verdict, condition_mask, condition_of, joined, verdict};

proptest! {
    /// 条件の印は前の値を保ち、種類の一番上のビットの欄に条件が入る。
    #[test]
    fn a_condition_lands_in_its_field(low in any::<u32>(), high in any::<u32>(), index in 0_u32..9, condition in any::<u8>()) {
        let mask = joined(Halves { low, high });
        prop_assert_eq!(mask.to_le_bytes().first().copied(), low.to_le_bytes().first().copied());
        let built = condition_mask(mask, 1 << index, condition);
        prop_assert_eq!(built.map(|built| built & (mask | BUILT)), Some(mask | BUILT));
        prop_assert_eq!(built.map(|built| condition_of(built, index)), Some(condition_of(mask, index) | (condition & 7)));
    }

    /// 組の「以上」は欄の辞書の順で、ビルド番号の「以上」は見せる版 9200 との比べ。
    #[test]
    fn versions_compare_in_order(major in 0_u32..12, minor in 0_u32..5, build in 9000_u32..9400) {
        let ge = u64::from(GREATER_EQUAL);
        let mask = BUILT | ge | (ge << 3) | (ge << 6);
        let answer = |holds: bool| Some(if holds { Verdict::Holds } else { Verdict::Older });
        let requested = Requested([major, minor, build, 2, 0, 0]);
        prop_assert_eq!(verdict(MAJOR | MINOR, mask, requested), answer((major, minor) <= (6, 2)));
        prop_assert_eq!(verdict(BUILD, mask, requested), answer(build <= 9200));
        let unset = crate::version::BUILT;
        prop_assert_eq!(verdict(MAJOR, unset, requested), answer(major == 6));
        prop_assert_eq!(verdict(MINOR, unset, requested), answer(minor == 2));
        prop_assert_eq!(verdict(BUILD, unset, requested), answer(false));
        prop_assert_eq!(verdict(0, mask, requested), Some(Verdict::BadArguments));
    }
}
