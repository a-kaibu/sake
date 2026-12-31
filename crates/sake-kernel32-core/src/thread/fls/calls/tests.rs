use core::num::NonZeroU32;

use kome::InstanceId;
use proptest::prelude::*;
use sake_winapi::args::Index as Raw;
use sake_winapi::error::WinError;
use sake_winapi::portable::{CodeAt, LongPtr, Portable as _};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{FiberSlots, Fls, ThreadId, fls_alloc, fls_get_value, fls_get_value2, fls_set_value};

struct Fake {
    fls: Fls<ThreadId>,
    wide: bool,
}

impl FiberSlots for Fake {
    fn fls(&mut self) -> &mut Fls<ThreadId> {
        &mut self.fls
    }

    fn current(&self) -> ThreadId {
        ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
    }

    fn wide(&self) -> bool {
        self.wide
    }
}

fn ran(answer: Result<Answer, Halt>) -> Result<Answer, TestCaseError> {
    answer.map_err(|halt| TestCaseError::fail(format!("{halt:?}")))
}

proptest! {
    #[test]
    fn a_value_is_read_back_from_its_thread(value: u64, wide: bool) {
        let mut state = Fake { fls: Fls::default(), wide };
        let callback = CodeAt::from_slot(0, Word::Narrow).map_err(|lost| TestCaseError::fail(format!("{lost:?}")))?;
        let index = ran(fls_alloc(&mut state, (callback,)))?.value;
        prop_assert_eq!(ran(fls_get_value(&mut state, (Raw(index),)))?.error, Some(WinError::INVALID_PARAMETER));
        ran(fls_set_value(&mut state, (Raw(index), LongPtr(value))))?;
        let kept = if wide { value } else { value & 0xFFFF_FFFF };
        for answer in [ran(fls_get_value(&mut state, (Raw(index),)))?, ran(fls_get_value2(&mut state, (Raw(index),)))?] {
            prop_assert_eq!(answer.long().is_some(), wide);
            prop_assert_eq!(answer.long().unwrap_or_else(|| u64::from(answer.value)), kept);
        }
    }

    #[test]
    fn a_number_outside_the_range_is_not_set(raw in 4080_u32.., value: u64) {
        let mut state = Fake { fls: Fls::default(), wide: false };
        prop_assert_eq!(ran(fls_set_value(&mut state, (Raw(raw), LongPtr(value))))?.value, 0);
        prop_assert_eq!(ran(fls_get_value(&mut state, (Raw(raw),)))?.value, 0);
    }
}
