//! タイマを合わせる関数の性質: 断る順と、合わせる内容と、最後のエラー。

use kome::{SignalMode, SignalSpec};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, Handle, Millis, Param, Period};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_winapi::word::{FALSE, TRUE};

use super::{Armed, Timers, cancel_waitable_timer, set_waitable_timer, set_waitable_timer_ex};
use crate::memory::copy::calls::tests::value;
use crate::testing::process;

const DUE: u32 = 0x1000;
const TIMER: Handle = Handle(4);

struct One {
    memory: BTreeMap<u32, u8>,
    process: kome::ProcessId,
    object: kome::ObjectId,
    armed: Option<Armed>,
    full: bool,
}

fn one(due: i64, full: bool) -> Result<One, TestCaseError> {
    let (mut kernel, process) = process();
    let object = kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
    let memory = (DUE..).zip(due.to_le_bytes()).collect();
    Ok(One { memory, process, object, armed: None, full })
}

impl Timers for One {
    fn timer(&mut self, _: &'static str, handle: Handle) -> Result<Result<kome::ObjectId, WinError>, Halt> {
        Ok(if handle == TIMER { Ok(self.object) } else { Err(WinError::INVALID_HANDLE) })
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.process)
    }

    fn arm(&mut self, _: kome::ObjectId, armed: Armed) -> Result<bool, Halt> {
        if self.full {
            return Ok(false);
        }
        self.armed = Some(armed);
        Ok(true)
    }

    fn disarm(&mut self, _: kome::ObjectId) -> Result<(), Halt> {
        self.armed = None;
        Ok(())
    }
}

proptest! {
    #[test]
    fn a_timer_is_armed_with_what_was_asked(due in any::<i64>(), period in 0_i32..1000, resume in any::<bool>(), full in any::<bool>()) {
        let mut state = one(due, full)?;
        let got = value(set_waitable_timer(&mut state, (TIMER, Va::new(DUE), Period(period), Va::new(0), Param(7), Bool32(u32::from(resume)))))?;
        if full {
            prop_assert_eq!(got, (FALSE, Some(WinError::NO_SYSTEM_RESOURCES)));
            prop_assert_eq!(state.armed, None);
        } else {
            prop_assert_eq!(got, (TRUE, Some(if resume { WinError::NOT_SUPPORTED } else { WinError::SUCCESS })));
            prop_assert_eq!(state.armed.map(|armed| (armed.due, armed.period.is_some(), armed.argument)), Some((due, period != 0, 7)));
        }
        prop_assert_eq!(value(cancel_waitable_timer(&mut state, (TIMER,)))?, (TRUE, None));
        prop_assert_eq!(state.armed, None);
        prop_assert_eq!(value(cancel_waitable_timer(&mut state, (Handle(8),)))?, (FALSE, Some(WinError::INVALID_HANDLE)));
    }

    #[test]
    fn a_negative_period_is_refused_before_the_reason(period in i32::MIN..0, reason in any::<u32>()) {
        let mut state = one(0, false)?;
        let got = value(set_waitable_timer_ex(&mut state, (TIMER, Va::new(DUE), Period(period), Va::new(0), Param(0), Va::new(reason), Millis(0))))?;
        prop_assert_eq!(got, (FALSE, Some(WinError::INVALID_PARAMETER)));
        prop_assert_eq!(state.armed, None);
    }
}
