//! 単位の数とバイトの数の性質。

use proptest::prelude::*;

use super::Family;

proptest! {
    /// A の単位は 1 バイト、W は 2 バイト。終わりの 0 は一単位。収まらない大きさだけを拒む。
    #[test]
    fn units_take_their_width(units in prop_oneof![0usize..0x1000, 0x7FFF_FFF0usize..0x8000_0010, 0xFFFF_FFF0usize..0x1_0000_0010], text in any::<u32>()) {
        for (family, width) in [(Family::Ansi, 1usize), (Family::Wide, 2)] {
            let bytes = units.saturating_mul(width);
            prop_assert_eq!(family.bytes(units), u32::try_from(bytes).ok());
            prop_assert_eq!(family.terminated(units), u32::try_from(bytes.saturating_add(width)).ok());
            prop_assert_eq!(family.place(text, units), u32::try_from(bytes).ok().map(|bytes| text.wrapping_add(bytes)));
        }
    }
}
