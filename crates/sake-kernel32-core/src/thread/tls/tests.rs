//! TLS の番号の割り当ての試験: 番号ごとの使用の印の表に、乱数で作った呼び出しの列を同じ順に当てる。

use super::Field;
use super::{INDEXES, Slots};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn calls_match_the_flag_table(before in prop_oneof![0usize..8, 1080usize..1090], ops in prop::collection::vec(prop::option::of(prop_oneof![0u32..12, 1080u32..1090]), 0..32)) {
        let mut slots = Slots::default();
        let mut used = vec![false; usize::try_from(INDEXES).unwrap()];
        for _ in 0..before {
            let _ = slots.take();
        }
        used.iter_mut().take(before).for_each(|flag| *flag = true);
        // `None` は確保、`Some` は解放。
        for op in ops {
            match op {
                None => {
                    let expected = used.iter().position(|flag| !*flag);
                    if let Some(flag) = expected.and_then(|at| used.get_mut(at)) {
                        *flag = true;
                    }
                    prop_assert_eq!(slots.take(), expected.map(|at| u32::try_from(at).unwrap()));
                }
                Some(index) => {
                    let flag = used.get_mut(usize::try_from(index).unwrap());
                    prop_assert_eq!(slots.free(index), flag.is_some_and(|flag| std::mem::replace(flag, false)));
                }
            }
        }
    }
}

proptest! {
    #[test]
    fn fields_are_evenly_spaced(index in 64u32..0x400, width in 4u32..=8, slots: u32) {
        let field = Field { index, width };
        let next = Field { index: index.saturating_add(1), width };
        prop_assert_eq!(field.direct(slots), slots.wrapping_add(index.saturating_mul(width)));
        prop_assert_eq!(next.expanded(64).saturating_sub(field.expanded(64)), width);
        prop_assert_eq!(Field { index: 64, width }.expanded(64), 0);
    }
}
