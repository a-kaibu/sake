use proptest::prelude::*;
use sake_win64::types::{Kind, widen_word};

use super::{HandlesIn, SecurityIn};
use crate::portable::Portable;
use crate::word::Word;

proptest! {
    /// 並べて書いたハンドルは、どちらの幅でも元の並びに読める。
    #[test]
    fn written_handles_are_read_back(handles in prop::collection::vec(any::<u32>(), 0..70), at in any::<u32>()) {
        for (width, stride) in [(Word::Narrow, 4), (Word::Wide, 8)] {
            let list = HandlesIn::from_slot(u64::from(at), width).expect("32 ビットに収まる番地");
            prop_assert_eq!(list.stride(), stride);
            let written: Vec<u8> = handles.iter().flat_map(|handle| widen_word(Kind::Handle, *handle).to_le_bytes().into_iter().take(stride)).collect();
            prop_assert_eq!(list.handles(&written), handles.clone());
        }
    }

    /// NULL は 0 番地だけ。
    #[test]
    fn only_address_zero_is_null(at in prop_oneof![Just(0u32), any::<u32>()]) {
        let security = SecurityIn::from_slot(u64::from(at), Word::Wide).expect("32 ビットに収まる番地");
        prop_assert_eq!(security.is_null(), at == 0);
    }
}
