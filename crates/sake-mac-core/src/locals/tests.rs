use proptest::prelude::*;
use sake_macho::Template;

use super::{Variables, asked};
use crate::thread::Destructor;

proptest! {
    /// 頼んだ長さの、16 バイトに揃うどの確保にも、揃えた塊が収まる。
    #[test]
    fn a_block_fits_in_what_was_asked(slot in 1_u64..1 << 40, len in 0_u64..1 << 20, exponent in 0_u32..15, offset in 0_u64..1 << 20) {
        let (raw, align) = (slot.saturating_mul(16), 1_u64 << exponent);
        let template = Template { start: 0, len, align };
        let size = asked(&template);
        let mut variables = Variables::default();
        prop_assert_eq!(variables.address(offset), None);
        let at = variables.place(raw, &template).unwrap();
        prop_assert!(size != 0 && at.is_multiple_of(align) && at >= raw && at.saturating_add(len) <= raw.saturating_add(size));
        prop_assert_eq!(variables.address(offset), Some(at.saturating_add(offset)));
        prop_assert_eq!(variables.release(), Some(raw));
        prop_assert_eq!(variables.address(offset), None);
    }

    /// 足した関数は後のものから返り、途中で足したものは次に返る。
    #[test]
    fn the_last_function_runs_first(values in proptest::collection::vec(any::<u64>(), 1..20), added in any::<u64>()) {
        let mut variables = Variables::default();
        for value in &values {
            variables.later(Destructor { at: 1, value: *value });
        }
        let mut back = values.clone();
        let last = back.pop();
        prop_assert_eq!(variables.next_function().map(|function| function.value), last);
        variables.later(Destructor { at: 1, value: added });
        prop_assert_eq!(variables.next_function().map(|function| function.value), Some(added));
        while let Some(value) = back.pop() {
            prop_assert_eq!(variables.next_function().map(|function| function.value), Some(value));
        }
        prop_assert_eq!(variables.next_function(), None);
    }
}
