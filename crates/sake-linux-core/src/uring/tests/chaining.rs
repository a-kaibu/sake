//! 連ねた要求の判断の性質。

use proptest::prelude::*;

use crate::uring::{Expect, Linkage, broken};

proptest! {
    #[test]
    fn a_chain_breaks_as_linux_does(flags in any::<u8>(), result in -200_i32..200, wanted in 0_u64..200, expiry_succeeds in any::<bool>(), refused in proptest::collection::vec(proptest::option::of(-40_i32..0), 0..8)) {
        let linkage = Linkage::of(flags);
        prop_assert_eq!(linkage == Linkage::Hard, flags & 0b1000 != 0);
        prop_assert_eq!(linkage == Linkage::Soft, flags & 0b1100 == 0b0100);
        prop_assert_eq!(Expect::Success.fails(result), result < 0);
        prop_assert!(!Expect::Never.fails(result));
        prop_assert_eq!(Expect::Length(wanted).fails(result), i64::from(result) != i64::try_from(wanted).unwrap());
        prop_assert_eq!(Expect::Sync.fails(result), result == -9);
        prop_assert_eq!(Expect::Timeout { expiry_succeeds }.fails(result), result < 0 && !(expiry_succeeds && result == -62));
        let results = broken(&refused);
        prop_assert_eq!(results.len(), refused.len());
        for (own, result) in refused.iter().zip(results) {
            prop_assert_eq!(result, match own { Some(own) => *own, None => -125 });
        }
    }
}
