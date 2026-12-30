//! 指し先を隠す値の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{decode_pointer, encode_pointer};

proptest! {
    #[test]
    fn a_decoded_pointer_is_the_encoded_one(pointer: u32) {
        let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
        let hidden = encode_pointer(Guest::sole(&mut memory), (Va::new(pointer),)).unwrap().value;
        prop_assert_eq!(decode_pointer(Guest::sole(&mut memory), (Va::new(hidden),)), Ok(Answer::new(pointer)));
    }
}
