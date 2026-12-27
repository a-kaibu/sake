use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn bits_are_kept_or_cleared(flags in any::<u32>(), bits in any::<u32>()) {
        prop_assert_eq!(kept(flags, Bits(bits)) | cleared(flags, Bits(bits)), flags);
        prop_assert_eq!(kept(flags, Bits(bits)) & !bits, 0);
        prop_assert_eq!(cleared(flags, Bits(bits)) & bits, 0);
    }

    #[test]
    fn handles_keep_the_low_serial_bits(serial in any::<u64>()) {
        let got = serial_handle(serial);
        prop_assert_eq!(got & 1, 1);
        prop_assert_eq!(u64::from(got >> 1), serial & 0x7FFF_FFFF);
    }

    #[test]
    fn releases_use_the_next_bit(shift in 0u32..15, down: bool) {
        let base = 1u32 << shift;
        prop_assert_eq!(transition(base, down), if down { base } else { base.saturating_mul(2) });
    }

    #[test]
    fn upper_words_sit_above_the_low_word(delta in any::<i16>(), low in 0u32..0x1_0000, code in any::<u8>(), flags in 0u32..4) {
        prop_assert_eq!(wheel_word(delta, low) >> 16, u32::from(delta.cast_unsigned()));
        prop_assert_eq!(wheel_word(delta, low) & 0xFFFF, low);
        prop_assert_eq!(scan_word(code, flags), u32::from(code).saturating_add(flags.saturating_mul(0x1_0000)));
        prop_assert_eq!(upper_word(code), u32::from(code).saturating_mul(0x1_0000));
    }
}
