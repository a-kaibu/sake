use sake_winapi::word::Word;
use proptest::prelude::*;

use super::{Filled, Texts};

proptest! {
    #[test]
    fn fields_are_written_in_order(info in 0..0x8000_0000u32, index in any::<i32>()) {
        let [head, name, kind] = Filled { index, name: b"name\0", kind: &[0] }.writes(info, Word::Narrow);
        let stored = head.1.get(4..8).map(<[u8]>::to_vec);
        prop_assert_eq!((head.0, head.1.len(), stored), (info, 12, Some(index.to_le_bytes().to_vec())));
        prop_assert!(name.0.wrapping_sub(info) == 12 && kind.0 > name.0);
    }

    #[test]
    fn prop_the_texts_go_to_their_fields(info in 0..0x8000_0000u32, display in "[a-z]{0,8}", kind in "[a-z]{0,8}", attributes in proptest::option::of(any::<u32>()), wide in any::<bool>()) {
        let (word, icon) = if wide { (Word::Wide, 8u32) } else { (Word::Narrow, 4) };
        let writes = Texts { display: display.as_bytes(), kind: kind.as_bytes(), attributes }.writes(info, word);
        let ended = |text: &str| [text.as_bytes(), &[0]].concat();
        let mut expected = vec![(info, vec![0; usize::try_from(icon).unwrap()])];
        if let Some(attributes) = attributes {
            expected.push((info.wrapping_add(icon).wrapping_add(4), attributes.to_le_bytes().to_vec()));
        }
        expected.extend([(info.wrapping_add(icon).wrapping_add(8), ended(&display)), (info.wrapping_add(icon).wrapping_add(268), ended(&kind))]);
        prop_assert_eq!(writes, expected);
    }
}
