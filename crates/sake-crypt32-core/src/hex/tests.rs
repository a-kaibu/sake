//! 十六進の読み方の試験。Windows 実機との照合は guest/crypt*.c の縦断試験。

use proptest::prelude::*;

use super::{Columns, Read, digits, lone_byte, read_columns, read_plain};

/// 番地も字の列も無い読み方は、区切りが在っても無くても、どの区切りでも同じバイトを読み、桁でない字で止まる。
#[test]
fn the_plain_reading_takes_any_separators() {
    for text in ["01080f", "01 08 0f", " 01-08,0F\r\n", "0108\t\t0f--"] {
        assert_eq!(read_plain(text.as_bytes()), Read { bytes: vec![1, 8, 15], whole: true }, "{text:?}");
    }
    for text in ["01 08 0", "01 08 x", "01 08 0 f"] {
        assert_eq!(read_plain(text.as_bytes()), Read { bytes: vec![1, 8], whole: false }, "{text:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どのバイトも、書いた 2 桁を区切りで繋いだ文字列から読み戻る。
    #[test]
    fn written_digits_read_back(data in proptest::collection::vec(any::<u8>(), 0..100), between in proptest::collection::vec(prop_oneof![Just(""), Just(" "), Just("-"), Just(","), Just("\r\n")], 0..100)) {
        let mut text = Vec::new();
        for (number, byte) in data.iter().enumerate() {
            text.extend(digits(*byte));
            text.extend(between.get(number).copied().unwrap_or(" ").bytes());
        }
        prop_assert_eq!(read_plain(&text), Read { bytes: data, whole: true });
    }

    /// 区切りの後ろの一バイトだけが「一つのバイトで終わる」で、二バイトは違う。
    #[test]
    fn a_lone_byte_is_only_one_pair(lead in "[ \t\r\n,-]{0,8}", first in any::<u8>(), second in any::<u8>()) {
        let mut text = lead.into_bytes();
        text.extend(digits(first));
        prop_assert!(lone_byte(&text));
        text.extend(digits(second));
        prop_assert!(!lone_byte(&text));
    }

    /// どんなバイト列を読んでも落ちず、バイトは字の半分より多くない。一つも読めなければ終わりまで読めたと言わない。
    #[test]
    fn any_columns_are_answered(text in prop_oneof![proptest::collection::vec(any::<u8>(), 0..120), "[0-9a-f \t\r\n.]{0,120}".prop_map(String::into_bytes)], address in any::<bool>(), units in any::<bool>()) {
        let read = read_columns(&text, Columns { address, units });
        prop_assert!(read.bytes.len() <= text.len() / 2);
        prop_assert!(!(read.whole && read.bytes.is_empty()));
    }
}
