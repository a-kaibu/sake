use proptest::prelude::*;

use super::{Asked, Directions, Peer, Setting, peer, setting, shutdown, sockaddr};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書いた番地はそのまま読め、長さと家族が違えば読まない。
    #[test]
    fn an_address_comes_back(address in any::<[u8; 4]>(), port in any::<u16>(), family in any::<u8>(), length in 0usize..24) {
        let given = Peer { address, port };
        let bytes = sockaddr(given);
        prop_assert_eq!(peer(&bytes), Some(given));
        let mut other = bytes.to_vec();
        other.resize(length, 0);
        prop_assert_eq!(peer(&other).is_some(), length == 16);
        let mut wrong = bytes;
        if let Some(byte) = wrong.get_mut(1) {
            *byte = family;
        }
        prop_assert_eq!(peer(&wrong).is_some(), family == 2);
    }

    /// 扱う設定は `SOL_SOCKET` の三つだけ。
    #[test]
    fn only_three_settings_are_known(level in prop_oneof![Just(0xFFFFu64), any::<u64>()], name in prop_oneof![Just(4u64), Just(0x1007), Just(0x1008), any::<u64>()]) {
        let known = level == 0xFFFF && matches!(name, 4 | 0x1007 | 0x1008);
        prop_assert_eq!(setting(Asked { level, name }).is_some(), known);
        if known && name == 4 {
            prop_assert_eq!(setting(Asked { level, name }), Some(Setting::Reuse));
        }
    }

    /// 閉じる向きは三つで、どれも少なくとも一つの向きを閉じる。
    #[test]
    fn three_ways_close_a_socket(how in -4i32..6) {
        let closed: Option<Directions> = shutdown(how);
        prop_assert_eq!(closed.is_some(), (0..3).contains(&how));
        if let Some(closed) = closed {
            prop_assert!(closed.read || closed.write);
        }
    }
}
