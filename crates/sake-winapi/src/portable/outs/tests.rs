//! [`super`] の試験。

use proptest::prelude::*;

use super::WordOut;
use crate::portable::Portable;
use crate::word::Word;

proptest! {
    /// 番地の幅の値は、x64 へは全部を、32 ビットへは収まるものだけを書く。
    #[test]
    fn a_long_word_keeps_its_width(value in any::<u64>(), at in any::<u32>()) {
        let wide = WordOut::from_slot(u64::from(at), Word::Wide).expect("32 ビットに収まる番地");
        prop_assert_eq!(wide.encoded_long(value).map(|bytes| bytes.to_vec()), Ok(value.to_le_bytes().to_vec()));
        let narrow = WordOut::from_slot(u64::from(at), Word::Narrow).expect("32 ビットに収まる番地");
        match u32::try_from(value) {
            Ok(low) => prop_assert_eq!(narrow.encoded_long(value).map(|bytes| bytes.to_vec()), Ok(low.to_le_bytes().to_vec())),
            Err(_) => prop_assert!(narrow.encoded_long(value).is_err() || value >> 32 == u64::from(u32::MAX)),
        }
    }
}
