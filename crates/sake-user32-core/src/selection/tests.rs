use proptest::prelude::*;

use super::Selection;

/// 長さと、その内外の位置と -1 が混ざる値。
fn position() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..12, Just(u32::MAX), any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn set_selection_keeps_the_order_inside_the_text(len in 0u32..10, asked in prop::collection::vec((position(), position()), 1..6)) {
        let mut selection = Selection::default();
        for (from, to) in asked {
            let (_, before) = selection.ends();
            selection = selection.chosen(from..to, len);
            let (first, last) = selection.ends();
            prop_assert!(first <= last);
            // -1 の始めは、前の選択の終わりに揃えて解く。他は長さに収めた二つの値の小さい方から大きい方まで。
            let mut want = if from == u32::MAX { [before, before] } else { [from.min(len), to.min(len)] };
            want.sort_unstable();
            prop_assert_eq!([first, last], want);
        }
    }
}
