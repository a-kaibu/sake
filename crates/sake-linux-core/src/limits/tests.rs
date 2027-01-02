use proptest::prelude::*;

use super::{CPU_TIME, DATA, DESCRIPTOR_COUNT, Declined, SPACE, Limit, Limits, MOST_DESCRIPTORS, STACK, UNLIMITED, Unlimited, default_limit, Overrun};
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

proptest! {
    #[test]
    fn memory_is_limited_in_whole_pages(space in any::<u64>(), soft in prop_oneof![Just(0_u64), 0_u64..1 << 30], hard in 1_u64 << 30..1 << 31, total in (0_u64..1 << 20).prop_map(|pages| pages.saturating_mul(4096))) {
        let mut limits = Limits::default();
        limits.set(SPACE, Limit { soft: space, hard: UNLIMITED }, false).unwrap();
        limits.set(DATA, Limit { soft, hard: UNLIMITED }, false).unwrap();
        limits.set(DATA, Limit { soft, hard }, false).unwrap();
        let memory = limits.memory();
        prop_assert_eq!(memory.holds(total), total <= (space / 4096).saturating_mul(4096));
        let most = if soft == 0 { hard } else { soft };
        prop_assert_eq!(memory.holds_data(total), total <= (most / 4096).saturating_mul(4096));
        prop_assert_eq!(memory.extends_break(), soft != 0);
    }
}

proptest! {
    #[test]
    fn cpu_time_overruns_like_linux(soft in prop_oneof![0_u64..8, Just(UNLIMITED)], beyond in prop_oneof![0_u64..8, Just(UNLIMITED)], mut times in proptest::collection::vec(0_u64..20_000_000_000, 0..30)) {
        let hard = soft.saturating_add(beyond);
        let mut limits = Limits::default();
        limits.set(CPU_TIME, Limit { soft, hard }, true).unwrap();
        times.sort_unstable();
        for used in times {
            let before = limits.get(CPU_TIME).unwrap().soft;
            let reached = |limit: u64| limit != UNLIMITED && used >= limit.saturating_mul(1_000_000_000);
            let expected = if before == UNLIMITED { None } else if reached(hard) { Some(Overrun::Kill) } else if reached(before) { Some(Overrun::Warn) } else { None };
            prop_assert_eq!(limits.charge(used), expected);
            let raised = u64::from(expected == Some(Overrun::Warn));
            prop_assert_eq!(limits.get(CPU_TIME).unwrap().soft, before.saturating_add(raised));
        }
    }
}

proptest! {
    #[test]
    fn the_limits_are_listed_in_columns(resource in 0_u32..16, soft: u64, extra: u64) {
        let mut limits = Limits::default();
        let wanted = Limit { soft: soft.min(soft.saturating_add(extra)), hard: soft.saturating_add(extra) };
        let changed = limits.set(resource, wanted, true).is_ok();
        let text = String::from_utf8(limits.listed()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        prop_assert_eq!(lines.len(), 17);
        let read = |field: &str| if field.trim() == "unlimited" { UNLIMITED } else { field.trim().parse().unwrap() };
        for (number, line) in (0_u32..).zip(&lines[1..]) {
            let limit = limits.get(number).unwrap();
            prop_assert_eq!(read(&line[26..46]), limit.soft);
            prop_assert_eq!(read(&line[47..67]), limit.hard);
        }
        if changed {
            prop_assert_eq!(limits.get(resource), Some(wanted));
        }
    }
}
