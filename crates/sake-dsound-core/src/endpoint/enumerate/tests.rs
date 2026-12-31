//! 装置の列挙の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Operation, Step};

use super::Enumerate;
use sake_winapi::portable::CodeAt;
use crate::device::Devices;
use crate::endpoint::ENUM_DEVICES;

proptest! {
    #[test]
    fn prop_every_device_is_offered_until_the_callback_stops(stop_after in 0_usize..8) {
        let mut memory = BTreeMap::new();
        let mut objects = BTreeMap::new();
        let mut step = Enumerate::start(Devices { guest: Guest::sole(&mut memory), objects: &mut objects }, (CodeAt::narrow(Va::new(0x40)), Va::new(1))).unwrap();
        let mut offered = 0_usize;
        while let Step::Ask(_, next) = step {
            offered = offered.saturating_add(1);
            let value = u32::from(offered <= stop_after);
            let returned = Returned { value, blocks: Vec::new() };
            step = Enumerate::resume(Devices { guest: Guest::sole(&mut memory), objects: &mut objects }, next, returned).unwrap();
        }
        prop_assert_eq!(offered, ENUM_DEVICES.len().min(stop_after.saturating_add(1)));
    }
}
