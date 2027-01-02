use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;

use super::*;
use crate::thread::fls::Fls;

struct Fake(Fls<ThreadId>);

fn thread(slot: u32) -> ThreadId {
    ThreadId::saved(slot, NonZeroU32::MIN, InstanceId::new(1))
}

impl FiberSlots for Fake {
    fn fls(&mut self) -> &mut Fls<ThreadId> {
        &mut self.0
    }

    fn current(&self) -> ThreadId {
        thread(0)
    }

    fn wide(&self) -> bool {
        true
    }
}

/// `raw` を放し、終わるまで進める。呼んだ後始末と答え。
fn freed(state: &mut Fake, raw: u32) -> Result<(Vec<Cleanup>, Answer), Halt> {
    let mut called = Vec::new();
    let mut step = FlsFree::start(state, (Raw(raw),))?;
    loop {
        match step {
            Step::Done(answer) => return Ok((called, answer)),
            Step::Ask(Clean(cleanup), next) => {
                called.push(cleanup);
                step = FlsFree::resume(state, next, ())?;
            }
        }
    }
}

proptest! {
    #[test]
    fn freeing_calls_every_cleanup_once_in_order(function: u32, values in proptest::collection::vec(any::<u64>(), 0..6)) {
        let mut state = Fake(Fls::default());
        let Ok(index) = state.0.alloc(function) else { return Err(TestCaseError::fail("番号が無い")) };
        for (slot, value) in (0..).zip(&values) {
            state.0.set(thread(slot), index, *value);
        }
        let expected: Vec<Cleanup> = values.iter().filter(|value| **value != 0 && function != 0).map(|value| (function, *value)).collect();
        prop_assert_eq!(freed(&mut state, index.get())?, (expected, Answer::new(TRUE)));
        prop_assert_eq!(freed(&mut state, index.get())?, (Vec::new(), Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
    }

    #[test]
    fn numbers_outside_the_range_free_nothing(raw in 4080_u32..) {
        let mut state = Fake(Fls::default());
        prop_assert_eq!(freed(&mut state, raw)?, (Vec::new(), Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
        prop_assert!(matches!(freed(&mut state, 0), Err(Halt::Refused(_))));
    }
}
