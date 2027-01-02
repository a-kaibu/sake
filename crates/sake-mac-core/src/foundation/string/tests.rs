//! 定数の文字列の中身と UTF-8。

use proptest::prelude::*;

use super::{constant, from_utf8, hash, utf8, width};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn constants_are_read(bytes in prop::collection::vec(any::<u8>(), 0..16), flags in any::<u64>()) {
        prop_assert_eq!(constant(0x7C8, &bytes), Some(bytes.iter().map(|byte| u16::from(*byte)).collect::<Vec<_>>()));
        let pairs: Vec<u8> = bytes.iter().flat_map(|byte| [*byte, 1]).collect();
        prop_assert_eq!(constant(0x7D0, &pairs), Some(bytes.iter().map(|byte| 0x100 + u16::from(*byte)).collect::<Vec<_>>()));
        if flags != 0x7C8 && flags != 0x7D0 {
            prop_assert_eq!((width(flags), constant(flags, &bytes)), (None, None));
        }
    }

    #[test]
    fn utf8_goes_and_comes_back(text in "\\PC{0,12}", lone in 0xD800_u16..0xE000) {
        let units = from_utf8(text.as_bytes()).unwrap();
        prop_assert_eq!(utf8(&units), Some(text.clone().into_bytes()));
        prop_assert_eq!(utf8(&[lone]), None);
        prop_assert_eq!(from_utf8(&[text.as_bytes(), &[0xFF]].concat()), None);
    }
}

proptest! {
    #[test]
    fn equal_strings_hash_alike(units: Vec<u16>, other: u16) {
        prop_assert_eq!(hash(&units), hash(&units.clone()));
        let longer = [units.as_slice(), &[other]].concat();
        prop_assert_ne!(hash(&units), hash(&longer));
    }
}
