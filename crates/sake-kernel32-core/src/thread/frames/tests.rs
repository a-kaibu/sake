use proptest::prelude::*;

use super::{Arguments, Clear, Popping, Select, Sizes};

proptest! {
    #[test]
    fn selected_bits_are_kept_and_set(flags: u32, keep: u32, set: u32) {
        let word = Select { flags, keep, set }.apply();
        prop_assert_eq!(word & set, set);
        prop_assert_eq!(word & !set, flags & keep & !set);
    }

    #[test]
    fn returning_pops_the_address_and_arguments(esp: u32, words in 0u32..64) {
        prop_assert_eq!(Popping { esp, words }.esp(), esp.wrapping_add(4).wrapping_add(words.wrapping_mul(4)));
    }

    #[test]
    fn frames_stack_downwards(sp in 0x10_0000u32.., context in 0u32..0x400, record in 0u32..0x80, block in 0u32..0x80) {
        let frames = Sizes { context, record, block }.below(sp);
        prop_assert_eq!(frames.context % 4, 0);
        prop_assert!(sp.saturating_sub(frames.context) >= context);
        prop_assert!(sp.saturating_sub(frames.context) < context.saturating_add(4));
        prop_assert_eq!(frames.context.saturating_sub(frames.record), record);
        prop_assert_eq!(frames.record.saturating_sub(frames.block), block);
    }

    #[test]
    fn arguments_take_a_word_each(top in 0x10_0000u32.., count in 0u32..0x100) {
        prop_assert_eq!(top.saturating_sub(Arguments { top, count }.esp()), count.saturating_mul(4));
    }

    #[test]
    fn cleared_bits_are_gone(flags: u32, mask: u32) {
        let left = Clear { flags, mask }.apply();
        prop_assert_eq!(left & mask, 0);
        prop_assert_eq!(left | (flags & mask), flags);
    }
}
