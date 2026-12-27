//! far ポインターとスタックの計算の性質。

use proptest::prelude::*;

use super::{FarPointer, Linear, LowWord, Moved, linear, low_word, popped, pushed, pushed_even, with_low_word};

proptest! {
    #[test]
    fn a_far_pointer_splits_into_its_words(value in any::<u32>()) {
        let far = FarPointer::from_u32(value);
        prop_assert_eq!(far.to_u32(), value);
        prop_assert_eq!(u32::from(far.offset), low_word(value));
        prop_assert_eq!(u32::from(far.selector), value >> 16);
    }

    #[test]
    fn a_low_word_keeps_the_high_word(register in any::<u32>(), word in any::<u16>()) {
        let set = with_low_word(LowWord { register, word });
        prop_assert_eq!((set >> 16, low_word(set)), (register >> 16, u32::from(word)));
    }

    #[test]
    fn addresses_wrap_at_32_bits(base in any::<u32>(), offset in any::<u32>()) {
        let sum = u64::from(base).saturating_add(offset.into());
        prop_assert_eq!(u64::from(linear(Linear { base, offset })), sum % (1 << 32));
    }

    #[test]
    fn a_stack_pointer_moves_back_after_a_push(sp in 0_u32..=0xFFFF, bytes in 0_u32..0x2_0000) {
        let down = pushed(Moved { sp, bytes });
        prop_assert!(down <= 0xFFFF);
        prop_assert_eq!(popped(Moved { sp: down, bytes }), sp);
        let even = pushed_even(Moved { sp, bytes });
        prop_assert!(even.is_multiple_of(2) && (even == down || even.checked_add(1) == Some(down)));
    }
}
