//! 構造体の欄の並びの性質。

use proptest::prelude::*;
use sake_winapi::word::Word;

use super::Record;

proptest! {
    #[test]
    fn prop_the_fields_follow_in_order(wide in any::<bool>(), size in any::<u32>(), address in any::<u32>(), value in any::<u64>()) {
        let (width, long, all, last) = if wide { (Word::Wide, 8, 20, 12) } else { (Word::Narrow, 4, 12, 8) };
        let bytes = Record::new(width).dword(size).pointer(address).long(value).bytes();
        prop_assert_eq!(bytes.len(), all);
        let (size, address, value) = (size.to_le_bytes(), address.to_le_bytes(), value.to_le_bytes());
        prop_assert_eq!(bytes.get(..4), Some(size.as_slice()));
        prop_assert_eq!(bytes.get(4..8), Some(address.as_slice()));
        prop_assert_eq!(bytes.get(last..), value.get(..long));
    }
}
