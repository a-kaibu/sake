//! 止め・再開・譲りの関数を、偽の触る所で呼ぶ。

use std::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_winapi::args::Handle;
use sake_winapi::step::{Answer, Halt};

use super::{Aimed, Running, aimed, get_current_thread, resume_thread, suspend_thread, switch_to_thread};
use crate::handles::{Object, ThreadRef};
use crate::thread::access::CURRENT_THREAD;
use crate::thread::calls::tests::{CALLER, State, state};

impl Running for State {
    fn current(&self) -> ThreadId {
        ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
    }

    fn suspend_count(&mut self, _: ThreadId) -> Result<u32, Halt> {
        Ok(self.suspended)
    }

    fn suspend(&mut self, _: ThreadId) -> Result<u32, Halt> {
        let previous = self.suspended;
        self.suspended = previous.saturating_add(1);
        Ok(previous)
    }

    fn unsuspend(&mut self, _: ThreadId) -> Result<u32, Halt> {
        let previous = self.suspended;
        self.suspended = previous.saturating_sub(1);
        Ok(previous)
    }

    fn ready(&mut self) -> usize {
        self.ready
    }
}

proptest! {
    #[test]
    fn a_suspended_thread_resumes(times in 1_u32..127, ready in 0_usize..3) {
        let mut state = state();
        prop_assert_eq!(get_current_thread(&mut state, ()), Ok(Answer::new(CURRENT_THREAD.0)));
        prop_assert_eq!(resume_thread(&mut state, (CURRENT_THREAD,)), Ok(Answer::new(0)));
        for previous in 0..times {
            prop_assert_eq!(suspend_thread(&mut state, (CURRENT_THREAD,)), Ok(Answer::new(previous)));
        }
        prop_assert_eq!(resume_thread(&mut state, (CURRENT_THREAD,)), Ok(Answer::new(times)));
        state.ready = ready;
        prop_assert_eq!(switch_to_thread(&mut state, ()), Ok(Answer::new(u32::from(ready > 0))));
    }

    #[test]
    fn a_handle_is_aimed_at_its_thread(access in any::<u32>(), right in 1_u32..0x1000) {
        let mut state = state();
        let current = state.current();
        state.handles.push(Object::Thread(ThreadRef { id: CALLER, access }));
        state.handles.push(Object::Thread(ThreadRef { id: 0x100, access }));
        let live = matches!(aimed(&mut state, current, Handle(0), right), Ok(Aimed::Live(_)));
        prop_assert_eq!(live, access & right == right);
        let gone = matches!(aimed(&mut state, current, Handle(1), right), Ok(Aimed::Exited | Aimed::Forbidden));
        prop_assert!(gone);
        prop_assert!(matches!(aimed(&mut state, current, Handle(9), right), Ok(Aimed::NotThread)));
    }
}
