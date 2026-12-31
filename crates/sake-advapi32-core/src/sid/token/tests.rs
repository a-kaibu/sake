use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{Handle, Psid, SidParts, SubAuthority};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::{Membership, allocate_and_initialize_sid, check_token_membership, free_sid};

const AUTHORITY: u32 = 0x100;
const OUT: u32 = 0x200;

proptest! {
    /// 割り当てた SID は、数の下の 1 バイトの部分を持つブロックで、一度だけ放せる。
    #[test]
    fn an_allocated_sid_is_freed_once(authority: [u8; 6], count in prop_oneof![0u32..12, any::<u32>()], parts: [u32; 8]) {
        let mut heap = SoleHeap::new();
        heap.guest().write(Va::new(AUTHORITY), &authority).unwrap();
        let [s0, s1, s2, s3, s4, s5, s6, s7] = parts.map(SubAuthority);
        let answer = allocate_and_initialize_sid(&mut heap, (Va::new(AUTHORITY), SidParts(count), s0, s1, s2, s3, s4, s5, s6, s7, WordOut::narrow(Va::new(OUT)))).unwrap();
        let count = u8::try_from(count & 0xFF).unwrap();
        if count > 8 {
            prop_assert_eq!(answer, Answer::fail(WinError::INVALID_SID, 0));
            prop_assert_eq!(heap.read(Va::new(OUT), 4), vec![0xCC; 4]);
            prop_assert!(heap.blocks.is_empty());
            return Ok(());
        }
        prop_assert_eq!(answer, Answer::new(1));
        let [sid] = heap.guest().words(Va::new(OUT)).unwrap();
        let mut bytes = vec![1, count];
        bytes.extend(authority);
        bytes.extend(parts.iter().take(usize::from(count)).flat_map(|part| part.to_le_bytes()));
        prop_assert_eq!(heap.read(Va::new(sid), u32::try_from(bytes.len()).unwrap()), bytes);
        prop_assert_eq!(free_sid(&mut heap, (Psid(sid),)), Ok(Answer::new(0)));
        prop_assert!(heap.blocks.is_empty());
        prop_assert!(matches!(free_sid(&mut heap, (Psid(sid),)), Err(Halt::Refused(_))));
    }

    /// 組み込みの三つの組の他は断り、答えは管理者に上げたかで決まる。
    #[test]
    fn only_builtin_groups_are_answered(group in prop_oneof![540u32..550, any::<u32>()], first in prop_oneof![Just(32u32), any::<u32>()], elevated: bool, token in 0u32..2) {
        let mut heap = SoleHeap::new();
        heap.guest().write(Va::new(AUTHORITY), &[1, 2, 0, 0, 0, 0, 0, 5]).unwrap();
        heap.guest().write_words(Va::new(AUTHORITY + 8), &[first, group]).unwrap();
        let done = check_token_membership(Membership { guest: heap.guest(), elevated }, (Handle(token), Psid(AUTHORITY), Va::new(OUT)));
        let expected = match (first, group, elevated) {
            (32, 544, elevated) => Some(elevated),
            (32, 545, false) => Some(true),
            (32, 547, false) => Some(false),
            _ => None,
        };
        match expected.filter(|_| token == 0) {
            Some(member) => {
                prop_assert_eq!(done, Ok(Answer::new(1)));
                prop_assert_eq!(heap.guest().words(Va::new(OUT)), Ok([u32::from(member)]));
            }
            None => prop_assert!(matches!(done, Err(Halt::Refused(_)))),
        }
    }
}
