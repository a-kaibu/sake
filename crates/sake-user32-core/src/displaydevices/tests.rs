use proptest::prelude::*;
use sake_winapi::args::{Flags, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::*;
use crate::testing::{guest_of, memory_at};

const INFO: u32 = 0x100;

proptest! {
    #[test]
    fn a_found_device_fills_what_fits(size in 0_u32..128, index in 0_u32..2, wide in any::<bool>()) {
        let mut memory = memory_at(INFO, &[size]);
        let view = View { guest: guest_of(&mut memory) };
        let args = (Va::new(0), Index(index), Va::new(INFO), Flags(0));
        let answer = if wide { enum_display_devices_w(view, args) } else { enum_display_devices_a(view, args) };
        prop_assert_eq!(answer, Ok(Answer::new(if index == 0 { TRUE } else { FALSE })));
        let changed = (4..128_u32).filter(|at| memory.get(&INFO.wrapping_add(*at)) != Some(&0xAA)).count();
        prop_assert_eq!(changed, sake_num::host_len(size.saturating_sub(4)));
    }

    #[test]
    fn a_device_is_named_or_not(upper in any::<bool>()) {
        let name = if upper { b"\\\\.\\DISPLAY1\0".to_vec() } else { b"\\\\.\\display1\0".to_vec() };
        let mut memory = memory_at(INFO, &[]);
        for (at, byte) in (INFO..).zip(name) {
            memory.insert(at, byte);
        }
        let mut guest = guest_of(&mut memory);
        prop_assert_eq!(asked(&mut guest, Encoding::Ansi, Va::new(INFO)), Ok(Asked::Monitors));
        prop_assert_eq!(asked(&mut guest, Encoding::Ansi, Va::new(0)), Ok(Asked::Adapters));
    }
}
