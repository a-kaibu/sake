use proptest::prelude::*;

use sake_winapi::args::{DataLength, DeviceNumber};
use sake_winapi::guest::{Guest, Va};

use sake_winapi::portable::SizeT;
use super::{joy_get_dev_caps_a, joy_get_num_devs, joy_get_pos_ex};
use crate::testing::Window;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_no_joystick_is_connected(id in prop_oneof![0..20_u32, any::<u32>()], size in prop_oneof![Just(404_u32), 0..500_u32]) {
        let mut memory = Window::default();
        let at = Va::new(Window::BASE);
        prop_assert_eq!(joy_get_num_devs((), ()).map(|answer| answer.value), Ok(16));
        prop_assert_eq!(joy_get_pos_ex((), (DeviceNumber(id), at)).map(|answer| answer.value), Ok(165));
        let value = joy_get_dev_caps_a(Guest::sole(&mut memory), (SizeT(u64::from(id)), at, DataLength(size))).map(|answer| answer.value);
        prop_assert_eq!(value, Ok(if id < 16 { 165 } else { 6 }));
        prop_assert_eq!(memory.written(), if id < 16 && size == 404 { vec![0; 404] } else { Vec::new() });
    }
}
