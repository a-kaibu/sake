use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn disabling_changes_one_bit(style in any::<u32>(), off in any::<bool>()) {
        let got = disabled(style, off);
        prop_assert_eq!(got ^ style, if enabled(style) == off { WS_DISABLED } else { 0 });
        prop_assert_eq!(enabled(got), !off);
    }

    #[test]
    fn removed_bits_are_the_only_change(style in any::<u32>()) {
        prop_assert_eq!(without_bars(style), style & 0xFFCF_FFFF);
        prop_assert_eq!(restored(style), style & 0xDFCF_FFFF);
        prop_assert_eq!(hidden(style), style & 0xEFFF_FFFF);
        prop_assert_eq!(without_vscroll(style), style & 0xFFDF_FFFF);
        prop_assert_eq!(visibility(style), style & 0x1000_0000);
    }
}
