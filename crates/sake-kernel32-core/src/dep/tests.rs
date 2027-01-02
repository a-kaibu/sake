//! DEP の方針の関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{Protected, get_process_dep_policy, set_process_dep_policy};

const IMAGE: u32 = 0x40_0000;
const OUT: u32 = 0x1000;

proptest! {
    #[test]
    fn a_marked_image_is_always_protected(flags in any::<u32>()) {
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (OUT..OUT.saturating_add(8)).map(|at| (at, 0)).collect();
        memory.extend((IMAGE + 0x3C..).zip(0x80_u32.to_le_bytes()));
        memory.extend((IMAGE + 0x80 + 92..).zip((0x0100_u32 << 16).to_le_bytes()));
        let got = get_process_dep_policy(Protected { image: IMAGE, guest: Guest::sole(&mut memory) }, (Handle(u32::MAX), Va::new(OUT), Va::new(OUT + 4)));
        prop_assert_eq!(got, Ok(Answer::new(1)));
        prop_assert_eq!(memory.get(&OUT), Some(&3));
        let set = set_process_dep_policy(Protected { image: IMAGE, guest: Guest::sole(&mut memory) }, (Flags(flags),));
        let error = if matches!(flags, 0 | 1 | 3) { WinError::ACCESS_DENIED } else { WinError::INVALID_PARAMETER };
        prop_assert_eq!(set, Ok(Answer::fail(error, 0)));
    }
}
