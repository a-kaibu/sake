use proptest::prelude::*;
use sake_winapi::args::Handle;
use sake_winapi::guest::{Guest, Va};

use super::app_policy;

proptest! {
    /// 方針を書くのは自分の疑似トークンとスレッドの疑似トークンだけで、書く値は 0。開いたトークンと書けない出力先は断る。
    #[test]
    fn only_pseudo_tokens_write_the_policy(handle in prop_oneof![Just(0_u32), 0xFFFF_FFFA_u32..=0xFFFF_FFFC, any::<u32>()]) {
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (0..4).map(|at| (at, 0xAA)).collect();
        let answered = app_policy(Guest::sole(&mut memory), (Handle(handle), Va::new(0)));
        let written = Guest::sole(&mut memory).read::<4>(Va::new(0)).unwrap();
        match handle {
            0xFFFF_FFFA..=0xFFFF_FFFC => prop_assert!(answered.is_ok() && written == [0; 4]),
            0 => prop_assert!(answered.is_ok() && written == [0xAA; 4]),
            _ => prop_assert!(answered.is_err()),
        }
        let unwritable = app_policy(Guest::sole(&mut memory), (Handle(0xFFFF_FFFC), Va::new(0x100)));
        prop_assert!(unwritable.is_err());
    }
}
