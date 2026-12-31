use proptest::prelude::*;

use super::{DESCRIPTOR_COUNT, Declined, Limit, Limits, MOST_DESCRIPTORS, STACK, UNLIMITED, Unlimited, default_limit};
use crate::errno::Errno;

proptest! {
    #[test]
    fn limits_change_like_linux(steps in proptest::collection::vec((0_u32..18, any::<u64>(), 0_u64..3_000_000, any::<bool>()), 0..20)) {
        let mut limits = Limits::default();
        for (resource, soft, hard, privileged) in steps {
            let before = limits.get(resource);
            prop_assert_eq!(before.is_none(), default_limit(resource).is_none());
            let wanted = Limit { soft: soft % 3_000_000, hard };
            let answer = limits.set(resource, wanted, privileged);
            match before {
                None => prop_assert_eq!(answer, Err(Declined::Errno(Errno::Invalid))),
                Some(before) if wanted.soft > wanted.hard => {
                    prop_assert_eq!(answer, Err(Declined::Errno(Errno::Invalid)));
                    prop_assert_eq!(limits.get(resource), Some(before));
                }
                Some(before) => {
                    let refused = resource == DESCRIPTOR_COUNT && hard > MOST_DESCRIPTORS || hard > before.hard && !privileged;
                    prop_assert_eq!(answer == Err(Declined::Errno(Errno::NotPermitted)), refused);
                    prop_assert_eq!(limits.get(resource), Some(if answer.is_ok() { wanted } else { before }));
                }
            }
        }
    }
}

proptest! {
    #[test]
    fn the_stack_limit_places_things_like_linux(soft in prop_oneof![0_u64..1 << 34, Just(UNLIMITED), any::<u64>()], bottom_up in any::<bool>()) {
        let mut limits = Limits::default();
        limits.set(STACK, Limit { soft, hard: UNLIMITED }, false).unwrap();
        let stack = limits.stack();
        prop_assert_eq!(stack.bytes(), soft);
        prop_assert_eq!(stack.argument_bytes(), (soft / 4).clamp(128 << 10, 6 << 20).min(soft));
        let task_end = 0xFFFF_E000_u64;
        let unlimited = if bottom_up { Unlimited::BottomUp } else { Unlimited::TopDown };
        let top = stack.mappings_top(task_end, unlimited);
        if soft == UNLIMITED && bottom_up {
            prop_assert_eq!(top, 0);
        } else {
            prop_assert_eq!(top.checked_rem(4096), Some(0));
            prop_assert!(top <= task_end.saturating_sub(128 << 20));
            prop_assert!(top >= task_end / 6);
            if (127 << 20..3 << 30).contains(&soft) {
                prop_assert_eq!(top, task_end.saturating_sub(soft).saturating_sub(1 << 20).next_multiple_of(4096));
            }
        }
    }
}
