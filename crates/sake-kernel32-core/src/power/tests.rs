//! 電源の状態を偽のメモリで。

use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};

use super::get_system_power_status;

#[test]
fn a_machine_without_a_battery() {
    let mut memory: BTreeMap<u32, u8> = (0x1000..0x100c).map(|at| (at, 0xCC)).collect();
    let answer = get_system_power_status(Guest::sole(&mut memory), (Va::new(0x1000),)).unwrap();
    assert_eq!((answer.value, answer.error), (1, None));
    assert_eq!(memory.get(&0x1001).copied(), Some(128));
}
