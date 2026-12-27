use proptest::prelude::*;

use super::{INTERRUPTS, Slot, USER_FLAGS, guest_eflags, low_half};

proptest! {
    #[test]
    fn slots_are_dwords(base in 0usize..0x1000, index in 0usize..0x100) {
        let first = Slot { base, index };
        let next = Slot { base, index: index.saturating_add(1) };
        prop_assert_eq!(Slot { base, index: 0 }.at(), base);
        prop_assert_eq!(next.at().saturating_sub(first.at()), 4);
    }

    #[test]
    fn only_user_flags_come_back(value: u32) {
        let back = guest_eflags(value);
        prop_assert_eq!(back & USER_FLAGS, value & USER_FLAGS | INTERRUPTS & USER_FLAGS);
        prop_assert_eq!(back & !(USER_FLAGS | INTERRUPTS), 0);
        prop_assert_eq!(back & INTERRUPTS, INTERRUPTS);
    }

    #[test]
    fn the_upper_half_is_dropped(value: u32) {
        prop_assert_eq!(low_half(value).to_le_bytes(), [value.to_le_bytes()[0], value.to_le_bytes()[1], 0, 0]);
    }
}
