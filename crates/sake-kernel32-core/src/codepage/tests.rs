//! 文字コードの変換の性質。

use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};

use super::oem437::{oem437_byte, oem437_unit};
use super::utf8::{decode, encode, encode_step, step, wide_units};
use super::western::{self, decompose, western, western_fit, western_unit};
use super::Encoded;

proptest! {
    /// 正しい UTF-8 は標準ライブラリと同じ UTF-16 になり、変え直すと同じバイトになる。
    #[test]
    fn valid_text_goes_there_and_back(text in ".{0,40}") {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let decoded = decode(text.as_bytes(), None);
        prop_assert_eq!(&decoded.units, &wide);
        prop_assert!(!decoded.invalid && !decoded.short);
        let filled = encode(&wide, None);
        prop_assert_eq!(filled.bytes.as_slice(), text.as_bytes());
        prop_assert!(!filled.invalid && !filled.short);
    }

    /// 入れ物があるときの答えは、大きさを問うた答えの先頭で、入りきらなければ足りない。
    #[test]
    fn a_buffer_takes_a_prefix(bytes in proptest::collection::vec(any::<u8>(), 0..24), units in proptest::collection::vec(any::<u16>(), 0..16), room in 0usize..32) {
        let all = decode(&bytes, None);
        let some = decode(&bytes, Some(room));
        prop_assert!(all.units.starts_with(&some.units) && some.units.len() == all.units.len().min(room));
        prop_assert_eq!(some.short, all.units.len() > room);
        prop_assert_eq!(some.invalid, all.invalid);
        let all = encode(&units, None);
        let some = encode(&units, Some(room));
        prop_assert!(all.bytes.starts_with(&some.bytes) && some.bytes.len() <= room);
        prop_assert_eq!(some.short, all.bytes.len() > room);
        prop_assert_eq!(some.invalid, all.invalid);
    }

    /// 一つの文字の読み書きは、列の中だけを読む。組にならない代用のほかは、書いたバイトが読んだ単位に戻る。
    #[test]
    fn one_character_at_a_time(bytes in proptest::collection::vec(any::<u8>(), 1..8), units in proptest::collection::vec(any::<u16>(), 1..4)) {
        let read = step(&bytes).absent(Absent::NotFound, super::utf8::Step { scalar: 0, len: 0, invalid: true });
        prop_assert!(read.len >= 1 && read.len <= bytes.len());
        let (_, count) = wide_units(read.scalar);
        prop_assert!(count == 1 || count == 2);
        if let Some(written) = encode_step(&units) {
            prop_assert!(written.read >= 1 && written.read <= units.len() && written.len >= 1 && written.len <= 4);
            if !written.invalid {
                let back = decode(written.bytes.get(..written.len).absent_default(Absent::PastEnd), None).units;
                prop_assert_eq!(Some(back.as_slice()), units.get(..written.read));
            }
        }
    }

    /// 1252 と 437 のバイトは文字になって同じバイトに戻る。似た文字への置き換えは表の文字を変えず、分けた文字は
    /// ASCII の字と結合する記号になる。
    #[test]
    fn single_byte_pages_go_there_and_back(byte in any::<u8>(), unit in any::<u16>(), best_fit in any::<bool>()) {
        prop_assert_eq!(western(western_unit(byte)), Some(byte));
        prop_assert_eq!(western_fit(western_unit(byte)), byte);
        prop_assert_eq!(oem437_byte(oem437_unit(byte)), Some(byte));
        let expected = match western(unit) {
            Some(byte) => Encoded::One(byte),
            None if best_fit && western_fit(unit) != b'?' => Encoded::One(western_fit(unit)),
            None => Encoded::Default,
        };
        prop_assert_eq!(western::encode(unit, best_fit), expected);
        if let Some([base, mark]) = decompose(unit) {
            prop_assert!(u8::try_from(base).is_ok_and(|b| b.is_ascii_alphabetic()) && (0x0300..0x0370).contains(&mark));
        }
    }
}
