use sake_winapi::word::Word;
use proptest::prelude::*;

use super::Filled;

proptest! {
    #[test]
    fn fields_are_written_in_order(info in 0..0x8000_0000u32, index in any::<i32>()) {
        let [head, name, kind] = Filled { index, name: b"name\0", kind: &[0] }.writes(info, Word::Narrow);
        let stored = head.1.get(4..8).map(<[u8]>::to_vec);
        prop_assert_eq!((head.0, head.1.len(), stored), (info, 12, Some(index.to_le_bytes().to_vec())));
        prop_assert!(name.0.wrapping_sub(info) == 12 && kind.0 > name.0);
    }
}
