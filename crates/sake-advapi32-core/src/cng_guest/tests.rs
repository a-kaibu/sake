use proptest::prelude::*;
use sake_winapi::args::Capacity;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::word::Word;

use super::{Cng, room};
use crate::bcrypt::calls::BcryptCase;

/// 読み書きできる範囲。
const END: u32 = 0x100;

proptest! {
    /// 範囲の中は読み書きした値のまま、外は断る。長すぎる長さも断る。
    #[test]
    fn what_is_outside_is_refused(at in 0_u32..0x200, len in 0_u32..0x40) {
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (0..END).map(|at| (at, 1)).collect();
        let mut cng = Cng::new(Guest::sole(&mut memory), BcryptCase::UnmeasuredHashUse.into());
        let inside = len == 0 || at.saturating_add(len) <= END;
        let read = cng.bytes_at(Va::new(at), Capacity(len));
        prop_assert_eq!(read.is_ok(), inside);
        let narrow = cng.pointer_at(Va::new(at), Word::Narrow);
        prop_assert_eq!(narrow.is_ok(), at.saturating_add(4) <= END);
        let written = cng.write(Va::new(at), &[2]);
        prop_assert_eq!(written.is_ok(), at < END);
        let long = cng.bytes_at(Va::new(0), Capacity(u32::MAX));
        prop_assert!(long.is_err());
        prop_assert_eq!(room(Va::new(at), Capacity(len)).is_some(), at != 0);
    }

    /// 4 GiB から先の番地の欄は断る。
    #[test]
    fn a_high_pointer_is_refused(pointer in any::<u64>()) {
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (0..END).map(|at| (at, 0)).collect();
        Guest::sole(&mut memory).write(Va::new(0), &pointer.to_le_bytes()).unwrap();
        let mut cng = Cng::new(Guest::sole(&mut memory), BcryptCase::UnmeasuredHashUse.into());
        let read = cng.pointer_at(Va::new(0), Word::Wide);
        prop_assert_eq!(read.is_ok(), u32::try_from(pointer).is_ok());
    }
}
