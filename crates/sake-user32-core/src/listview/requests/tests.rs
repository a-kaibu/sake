use proptest::prelude::*;

use super::{Fields, initial_state, insertable, readable, settable, state_change};
use crate::cases::User32Case;
use crate::listview::{SELECTED, Wanted};

proptest! {
    #[test]
    fn the_fields_of_each_request_are_checked(mask in 0u32..16, subitem in 0u32..3) {
        let fields = Fields { mask, subitem };
        prop_assert_eq!(insertable(fields).is_ok(), mask & 1 != 0 && mask & !0xF == 0 && subitem == 0);
        prop_assert_eq!(settable(fields).is_ok(), mask != 0 && mask & !0x7 == 0 && (subitem == 0 || mask == 1));
        prop_assert_eq!(readable(mask).is_ok(), mask & !0xF == 0);
    }

    #[test]
    fn only_the_target_counts(index in 0u32..6, single in any::<bool>()) {
        let states = [0u32; 4];
        let out = state_change(&states, index, Wanted { mask: SELECTED, bits: SELECTED }, single);
        match out {
            Ok(Some(stated)) => {
                prop_assert_eq!(stated.answer, 1);
                prop_assert!(stated.plans.iter().all(|(plan, counts)| *counts == (plan.target.item == index)));
            }
            Ok(None) => prop_assert!(index >= 4),
            Err(case) => prop_assert_eq!(case, User32Case::ListItemForm),
        }
        let all = state_change(&states, u32::MAX, Wanted { mask: SELECTED, bits: SELECTED }, true);
        prop_assert!(matches!(all, Ok(Some(stated)) if stated.answer == 0));
        prop_assert_eq!(state_change(&states, 0, Wanted { mask: 0x100, bits: 0 }, single), Err(User32Case::ListItemForm));
    }

    #[test]
    fn an_insert_takes_only_held_state(bits in 0u32..16) {
        let wanted = Wanted { mask: bits, bits };
        let out = initial_state(0x8, wanted);
        if bits == 0 {
            prop_assert_eq!(out, Ok(None));
        } else {
            prop_assert_eq!(out.is_ok(), bits & !3 == 0);
        }
        prop_assert_eq!(initial_state(0x1, wanted), Ok(None));
    }
}
