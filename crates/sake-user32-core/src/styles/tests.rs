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
        let zoomable = style & 0x00C4_0000 == 0x00C4_0000;
        prop_assert_eq!(framing(style), style & if zoomable { 0xF6CF_FFFF } else { 0xF7CF_FFFF });
    }

    /// 棒の拡張の様式は二つの縁を外し、版 6 でなければ沈んだ縁一つにする。他の印は変えない。
    #[test]
    fn a_bar_keeps_only_its_own_edge(ex_style: u32, themed: bool) {
        let made = bar_edge(ex_style, themed);
        prop_assert_eq!(made & 0x0300, 0);
        prop_assert_eq!(made & 0x0002_0000, if themed { ex_style & 0x0002_0000 } else { 0x0002_0000 });
        prop_assert_eq!(made & !0x0002_0300, ex_style & !0x0002_0300);
    }
}
