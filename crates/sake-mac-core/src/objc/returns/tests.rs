//! 組み立てた命令が、組み立てた行き先を答える。

use proptest::prelude::*;

use super::{Receiving, jump, receiving};

/// `after` から `to` への 32 ビットの距離を `head` の後に置く。
fn instruction(head: &[u8], distance: i32) -> Vec<u8> {
    [head, &distance.to_le_bytes()].concat()
}

proptest! {
    #[test]
    fn the_receiving_calls_are_read(at in any::<u64>(), distance in any::<i32>(), other in prop::collection::vec(any::<u8>(), 0..12)) {
        let target = |length: u64| at.wrapping_add(length).wrapping_add_signed(i64::from(distance));
        prop_assert_eq!(receiving(&instruction(&[0x48, 0x89, 0xC7, 0xE8], distance), at), Some(Receiving::Call(target(8))));
        prop_assert_eq!(receiving(&instruction(&[0x48, 0x89, 0xC7, 0xFF, 0x15], distance), at), Some(Receiving::Through(target(9))));
        prop_assert_eq!(jump(&instruction(&[0xFF, 0x25], distance), at), Some(target(6)));
        if !other.starts_with(&[0x48, 0x89, 0xC7]) {
            prop_assert_eq!(receiving(&other, at), None);
        }
        if !other.starts_with(&[0xFF, 0x25]) {
            prop_assert_eq!(jump(&other, at), None);
        }
    }
}
