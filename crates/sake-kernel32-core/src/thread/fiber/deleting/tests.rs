use proptest::prelude::*;

use super::*;
use crate::cases::Kernel32Case;

/// 消そうとするファイバー。
struct Fake {
    deleting: Result<Deleting, Halt>,
    released: Vec<Va>,
}

impl Records for Fake {
    fn forsake(&mut self, _: Va) -> Result<Deleting, Halt> {
        self.deleting.clone()
    }

    fn release(&mut self, record: Va) -> Result<Answer, Halt> {
        self.released.push(record);
        Ok(Answer::new(0))
    }
}

proptest! {
    #[test]
    fn a_fiber_goes_only_after_its_cleanups(at: u32, cleanups in proptest::collection::vec(any::<(u32, u64)>(), 0..6)) {
        let record = Va::new(at);
        let mut state = Fake { deleting: Ok(Deleting::Cleans(cleanups.clone())), released: Vec::new() };
        let mut step = DeleteFiber::start(&mut state, (record,))?;
        for cleanup in cleanups {
            let Step::Ask(Errand::Clean(Clean(called)), next) = step else { return Err(TestCaseError::fail("後始末を呼ばない")) };
            prop_assert_eq!(called, cleanup);
            prop_assert!(state.released.is_empty());
            step = DeleteFiber::resume(&mut state, next, ())?;
        }
        prop_assert_eq!(step, Step::Done(Answer::new(0)));
        prop_assert_eq!(state.released, vec![record]);
    }

    #[test]
    fn the_current_fiber_ends_its_thread(at: u32) {
        let mut state = Fake { deleting: Ok(Deleting::EndsThread), released: Vec::new() };
        prop_assert_eq!(DeleteFiber::start(&mut state, (Va::new(at),))?, Step::Ask(Errand::EndThread(1), Next::Ended));
        prop_assert!(DeleteFiber::resume(&mut state, Next::Ended, ()).is_err());
        state.deleting = Err(Halt::Refused(Kernel32Case::FiberUnknown.into()));
        prop_assert!(DeleteFiber::start(&mut state, (Va::new(at),)).is_err());
        prop_assert!(state.released.is_empty());
    }
}
