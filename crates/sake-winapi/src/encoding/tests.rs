//! 単位の数とバイトの数、名前のつづりの性質。

use proptest::prelude::*;

use super::Encoding;

proptest! {
    /// A の単位は 1 バイト、W は 2 バイト。終わりの 0 は一単位。収まらない大きさだけを拒む。
    #[test]
    fn units_take_their_width(units in prop_oneof![0usize..0x1000, 0x7FFF_FFF0usize..0x8000_0010, 0xFFFF_FFF0usize..0x1_0000_0010], text in any::<u32>()) {
        for (encoding, width) in [(Encoding::Ansi, 1usize), (Encoding::Wide, 2)] {
            let bytes = units.saturating_mul(width);
            prop_assert_eq!(encoding.bytes(units), u32::try_from(bytes).ok());
            prop_assert_eq!(encoding.terminated(units), u32::try_from(bytes.saturating_add(width)).ok());
            prop_assert_eq!(encoding.place(text, units), u32::try_from(bytes).ok().map(|bytes| text.wrapping_add(bytes)));
        }
    }

    /// つづった名前は、単位ごとに読むと元の文字と終わりの 0 一つになる。
    #[test]
    fn a_spelled_name_reads_back(text in "[ -~]{0,40}") {
        for encoding in [Encoding::Ansi, Encoding::Wide] {
            let bytes = encoding.spelled(&text);
            let units: Vec<u16> = match encoding {
                Encoding::Ansi => bytes.iter().map(|byte| u16::from(*byte)).collect(),
                Encoding::Wide => bytes.chunks(2).map(|pair| pair.iter().rev().fold(0, |unit, byte| (unit << 8) | u16::from(*byte))).collect(),
            };
            prop_assert_eq!(units, text.encode_utf16().chain([0]).collect::<Vec<_>>());
        }
    }
}
