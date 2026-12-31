use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};

use super::{get_version_ex_a, get_version_ex_w};
use crate::testing::process;

const INFO: u32 = 0x1000;

proptest! {
    /// 二つの大きさの構造だけに版を書き、他の大きさは FALSE で何も書かない。
    #[test]
    fn only_the_two_sizes_are_filled(size in prop_oneof![Just(148_u32), Just(156), Just(276), Just(284), 0u32..300], wide: bool) {
        let (_kernel, id) = process();
        let mut memory: BTreeMap<u32, u8> = (INFO..).take(0x130).map(|at| (at, 0xEE)).collect();
        memory.extend((INFO..).zip(size.to_le_bytes()));
        let guest = Guest::new(&mut memory, id);
        let answer = if wide { get_version_ex_w(guest, (Va::new(INFO),)) } else { get_version_ex_a(guest, (Va::new(INFO),)) };
        let known = if wide { [276, 284] } else { [148, 156] }.contains(&size);
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(u32::from(known)));
        prop_assert_eq!(memory.get(&INFO.saturating_add(4)), Some(&if known { 6 } else { 0xEE }));
    }
}
