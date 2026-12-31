use proptest::prelude::*;

use super::{DESCRIPTOR_COUNT, Declined, Limit, Limits, MOST_DESCRIPTORS, STACK, StackLimit, UNLIMITED, default_limit};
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
    fn the_stack_limit_is_what_linux_grows_to(soft in any::<u64>()) {
        let mut limits = Limits::default();
        let answer = limits.set(STACK, Limit { soft, hard: UNLIMITED }, false);
        // (128 MiB の隙間に収まる大きさまでは守らせる)
        prop_assert_eq!(answer.is_ok(), soft <= 127 << 20);
        prop_assert_eq!(limits.stack().bytes(), if answer.is_ok() { soft } else { StackLimit::default().bytes() });
        let room = StackLimit(soft).arguments();
        prop_assert!((128 << 10..=6 << 20).contains(&room));
        prop_assert!(room == 128 << 10 || room <= soft / 4);
    }
}
