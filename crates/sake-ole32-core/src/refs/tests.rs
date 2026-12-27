use proptest::prelude::*;
use super::{Released, added, released};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 一つ足して放すと元の数に戻る。足せないのは上限だけ。
    #[test]
    fn adding_and_releasing_undo_each_other(refs in prop_oneof![Just(0u32), Just(1), Just(u32::MAX), any::<u32>()]) {
        match added(refs) {
            None => prop_assert_eq!(refs, u32::MAX),
            Some(more) => match released(more) {
                Some(Released::Left(left)) => prop_assert_eq!(left.get(), refs),
                Some(Released::Last) => prop_assert_eq!(refs, 0),
                None => prop_assert!(false),
            },
        }
    }
}
