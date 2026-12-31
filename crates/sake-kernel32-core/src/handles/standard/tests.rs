use proptest::prelude::*;
use sake_winapi::args::Number;

use super::{Handle, StandardHandles, get_std_handle, set_std_handle};

struct Fake([Handle; 3]);

impl StandardHandles for Fake {
    fn standard(&mut self) -> &mut [Handle; 3] {
        &mut self.0
    }
}

const WHICH: [u32; 3] = [0xFFFF_FFF6, 0xFFFF_FFF5, 0xFFFF_FFF4];

proptest! {
    #[test]
    fn a_set_handle_is_got_from_its_own_slot_only((slot, which) in prop::sample::select(vec![0_usize, 1, 2]).prop_map(|slot| (slot, WHICH.into_iter().nth(slot))), value: u32, before: [u32; 3]) {
        let mut state = Fake(before.map(Handle));
        let which = which.ok_or_else(|| TestCaseError::fail("番号"))?;
        set_std_handle(&mut state, (Number(which), Handle(value))).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        for (other, (asked, old)) in WHICH.into_iter().zip(before).enumerate() {
            let got = get_std_handle(&mut state, (Number(asked),)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
            prop_assert_eq!(got.value, if other == slot { value } else { old });
        }
    }

    #[test]
    fn other_numbers_change_nothing(which: u32, value: u32, before: [u32; 3]) {
        prop_assume!(!WHICH.contains(&which));
        let mut state = Fake(before.map(Handle));
        set_std_handle(&mut state, (Number(which), Handle(value))).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert_eq!(state.0, before.map(Handle));
    }
}
