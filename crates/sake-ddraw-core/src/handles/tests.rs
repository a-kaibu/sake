//! ハンドルの表の性質。

use proptest::prelude::*;

use super::{Handles, Swap};

proptest! {
    /// 入れ替えの列の後も、ハンドルと面は一対一で、二度の同じ入れ替えは元に戻る。
    #[test]
    fn swaps_keep_one_handle_per_surface(swaps in prop::collection::vec((0_u32..5, 0_u32..5), 0..12), last in (0_u32..5, 0_u32..5)) {
        let mut handles = Handles::default();
        for (first, second) in swaps {
            handles.swap(Swap { first, second });
        }
        for core in 0..5 {
            prop_assert_eq!(handles.core_of(handles.handle_of(core)), core);
        }
        let before: Vec<u32> = (0..5).map(|core| handles.handle_of(core)).collect();
        let (first, second) = last;
        handles.swap(Swap { first, second });
        prop_assert_eq!(handles.handle_of(first), before[usize::try_from(second).unwrap()]);
        handles.swap(Swap { first, second });
        prop_assert_eq!((0..5).map(|core| handles.handle_of(core)).collect::<Vec<_>>(), before);
    }

    /// 消えた面を指すハンドルは残らない。
    #[test]
    fn a_forgotten_surface_has_no_other_handle(first in 0_u32..5, second in 0_u32..5) {
        let mut handles = Handles::default();
        handles.swap(Swap { first, second });
        handles.forget(first);
        prop_assert_eq!(handles.handle_of(first), first);
    }
}
