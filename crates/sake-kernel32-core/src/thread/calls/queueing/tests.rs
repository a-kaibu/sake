use proptest::prelude::*;

use super::*;
use crate::handles::ThreadRef;
use crate::thread::calls::tests::{CALLER, State, state};

impl Queueing for State {
    fn queue(&mut self, _: ThreadId, routine: Va, data: Param) -> Result<(), Halt> {
        self.queued.push((routine, data));
        Ok(())
    }
}

proptest! {
    /// 権利のある、動いているスレッドのハンドルだけが手続きを積み、渡した手続きと値をそのまま渡す。
    #[test]
    fn only_a_living_thread_takes_a_routine(access in any::<u32>(), routine in any::<u32>(), data in any::<u32>()) {
        let mut state = state();
        state.handles = vec![Object::Thread(ThreadRef { id: CALLER, access }), Object::Thread(ThreadRef { id: 0x100, access: SET_CONTEXT }), Object::Null];
        let mut asked = |handle| queue_user_apc(&mut state, (Va::new(routine), Handle(handle), Param(data)));
        let allowed = access & SET_CONTEXT != 0;
        prop_assert_eq!(asked(0)?, if allowed { Answer::new(TRUE) } else { Answer::fail(WinError::ACCESS_DENIED, FALSE) });
        prop_assert_eq!(asked(1)?, Answer::fail(WinError::GEN_FAILURE, FALSE));
        prop_assert_eq!(asked(2)?, Answer::fail(WinError::INVALID_HANDLE, FALSE));
        prop_assert_eq!(state.queued, if allowed { vec![(Va::new(routine), Param(data))] } else { Vec::new() });
    }
}
