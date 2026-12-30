//! 通し番号の GUID の性質。

use proptest::prelude::*;

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{Serial, co_create_guid, guid};
use crate::guid::calls::{E_INVALIDARG, S_OK};

proptest! {
    /// どの番号でも版 4 と RFC 4122 の変種で、番号が違えば違う。
    #[test]
    fn guids_are_version_4_and_differ(serial in any::<u64>(), other in any::<u64>()) {
        let bytes = guid(serial);
        prop_assert_eq!(bytes.get(7).map(|byte| byte >> 4), Some(4));
        prop_assert_eq!(bytes.get(8).map(|byte| byte >> 6), Some(2));
        prop_assert_eq!(guid(other) == bytes, other == serial);
    }
}

proptest! {
    /// NULL でない出力先へは次の番号の GUID を書いて番号を進め、NULL では何も変えない。
    #[test]
    fn the_call_hands_out_the_next_number(start in 0..100_u64, calls in prop::collection::vec(any::<bool>(), 0..8)) {
        let mut made = start;
        for null in calls {
            let mut memory: sake_ordered::BTreeMap<u32, u8> = (0x100..0x110).map(|at| (at, 0)).collect();
            let before = made;
            let out = Va::new(if null { 0 } else { 0x100 });
            let answer = co_create_guid(Serial { guest: Guest::sole(&mut memory), made: &mut made }, (out,)).unwrap();
            if null {
                prop_assert_eq!((answer, made), (Answer::new(E_INVALIDARG), before));
            } else {
                prop_assert_eq!((answer, made), (Answer::new(S_OK), before.wrapping_add(1)));
                prop_assert_eq!(Guest::sole(&mut memory).read::<16>(out).unwrap(), guid(before));
            }
        }
    }
}
