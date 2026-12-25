//! 一時ファイルの名前の性質。Windows 実機との照合は sake の guest/tmpname.c の縦断試験。

use proptest::prelude::*;

use super::{first_number, temp_name, usable_number};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn every_temp_number_uses_short_uppercase_hex() {
    for number in 0..=u16::MAX {
        let expected = format!("C:\\T\\abc{number:X}.tmp");
        for dir in ["C:\\T", "C:\\T\\"] {
            assert_eq!(temp_name(&units(dir), &units("abcd"), number), units(&expected));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 名前は、ディレクトリ、区切り、接頭辞の先頭の 3 単位、番号、`.tmp` の順に並ぶ。
    #[test]
    fn a_name_is_its_parts(dir in proptest::collection::vec(1u16..0x80, 0..20), prefix in proptest::collection::vec(1u16..0x80, 0..6), number in any::<u16>()) {
        let name = temp_name(&dir, &prefix, number);
        let mut expected = dir.clone();
        if !matches!(dir.last(), Some(0x5C | 0x2F)) {
            expected.push(0x5C);
        }
        expected.extend(prefix.iter().take(3));
        expected.extend(units(&format!("{number:X}.tmp")));
        prop_assert_eq!(name, expected);
    }

    /// 最初の番号は時刻の下の 16 ビットで、使う番号は 0 にならない。
    #[test]
    fn numbers_come_from_the_clock_and_are_never_zero(millis in any::<u64>()) {
        let first = first_number(millis);
        prop_assert_eq!(u64::from(first), millis % 0x1_0000);
        prop_assert!(usable_number(first) != 0);
    }
}
