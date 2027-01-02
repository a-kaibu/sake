//! `WSASocket` の旗を、ビットを一つずつ見る模型と比べる。

use proptest::prelude::*;

use super::{Inheritance, Kind, flagged};

proptest! {
    /// 受けるのは OVERLAPPED (0)・NO_HANDLE_INHERIT (7)・REGISTERED_IO (8) と、UDP の C_LEAF (2)・D_LEAF (4) のビットだけ。
    /// 継がないのは 7 か 8 のビットがあるとき。
    #[test]
    fn flags_are_taken_bit_by_bit(flags in prop_oneof![0..0x200u32, any::<u32>()], udp in any::<bool>()) {
        let kind = if udp { Kind::Datagram } else { Kind::Stream { nodelay: false } };
        let set: Vec<u32> = (0..u32::BITS).filter(|&bit| flags.checked_shr(bit).is_some_and(|rest| rest & 1 == 1)).collect();
        let accepted = set.iter().all(|bit| [0, 7, 8].contains(bit) || udp && [2, 4].contains(bit));
        let kept = set.contains(&7) || set.contains(&8);
        let expected = accepted.then_some(if kept { Inheritance::Kept } else { Inheritance::Inherited });
        prop_assert_eq!(flagged(flags, kind), expected);
    }
}
