//! 十六進の読み方の試験。Windows 実機との照合は guest/crypt*.c の縦断試験。

use proptest::prelude::*;

use super::{Read, digits, read_plain};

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
}
