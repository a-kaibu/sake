//! 版の比べの関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{ver_set_condition_mask, verify_version_info_a, verify_version_info_w};
use crate::cases::Kernel32Case;

const AT: u32 = 0x1000;

fn info(size: u32) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (AT..).take(284).map(|at| (at, 0)).collect();
    for (at, byte) in (AT..).zip(size.to_le_bytes()) {
        memory.insert(at, byte);
    }
    memory
}

proptest! {
    #[test]
    fn a_condition_keeps_its_low_byte(condition: u32) {
        let mut memory = BTreeMap::new();
        let whole = ver_set_condition_mask(Guest::sole(&mut memory), (Number(0), Number(0), Flags(1), Flags(condition)));
        let byte = ver_set_condition_mask(Guest::sole(&mut memory), (Number(0), Number(0), Flags(1), Flags(condition & 0xFF)));
        prop_assert_eq!(whole, byte);
    }

    #[test]
    fn other_sizes_are_refused(size in any::<u32>().prop_filter("測った大きさの外", |size| *size != 284 && *size != 156)) {
        let mut memory = info(size);
        let refused = verify_version_info_w(Guest::sole(&mut memory), (Va::new(AT), Flags(1), Number(0), Number(0)));
        prop_assert_eq!(refused, Err(Halt::Refused(Kernel32Case::UnmeasuredVersionInfoSize.into())));
    }

    #[test]
    fn comparing_nothing_is_a_bad_argument(low: u32, high: u32) {
        let mut memory = info(284);
        let answer = verify_version_info_w(Guest::sole(&mut memory), (Va::new(AT), Flags(0), Number(low), Number(high)));
        let bad = sake_winapi::error::WinError::BAD_ARGUMENTS;
        prop_assert_eq!(answer, Ok(Answer::fail(bad, 0)));
    }

    #[test]
    fn the_narrow_form_ignores_the_size(size: u32) {
        let mut memory = info(size);
        let answer = verify_version_info_a(Guest::sole(&mut memory), (Va::new(AT), Flags(0), Number(0), Number(0)));
        prop_assert_eq!(answer, Ok(Answer::fail(sake_winapi::error::WinError::BAD_ARGUMENTS, 0)));
    }
}
