use kome::ProcessId;
use proptest::prelude::*;

use super::*;
use crate::handles::ThreadRef;
use crate::thread::calls::tests::{CALLER, State, state};

/// 終了コードの出力先。
const OUT: u32 = 0x1000;

impl Ending for State {
    fn living(&self) -> usize {
        self.ready
    }

    fn kill(&mut self, _: ThreadId, _: ExitNumber) -> Result<(), Halt> {
        Err(Halt::Broken(Broken::State("スレッドは呼んだものだけ")))
    }

    fn child_code(&self, _: ProcessId) -> Result<Option<u32>, Halt> {
        Ok(None)
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }
}

proptest! {
    /// 自分は他のスレッドがあるときだけ離れ、終わったスレッドは何もせず TRUE。
    #[test]
    fn only_the_caller_leaves(code in any::<u32>(), living in 1_usize..4) {
        let mut state = state();
        state.ready = living;
        state.handles = vec![Object::Thread(ThreadRef { id: 0x100, access: TERMINATE }), Object::Null];
        let own = TerminateThread::leave(&mut state, (CURRENT_THREAD, ExitNumber(code)));
        if living > 1 {
            prop_assert_eq!(own?, Step::Ask(Departure::KillThread(code), ()));
        } else {
            prop_assert!(matches!(own, Err(Halt::Refused(_))));
        }
        prop_assert_eq!(TerminateThread::leave(&mut state, (Handle(0), ExitNumber(code)))?, Step::Done(Answer::new(TRUE)));
        prop_assert_eq!(TerminateThread::leave(&mut state, (Handle(1), ExitNumber(code)))?, Step::Done(Answer::fail(WinError::INVALID_HANDLE, FALSE)));
    }

    /// 問う権利のどれかがあれば、動いているスレッドの STILL_ACTIVE を書く。無ければ書かない。
    #[test]
    fn a_query_writes_the_code(access in any::<u32>()) {
        let mut state = state();
        state.memory.put(OUT, &[0; 4]);
        state.handles = vec![Object::Thread(ThreadRef { id: CALLER, access }), Object::Null];
        let answer = get_exit_code_thread(&mut state, (Handle(0), Va::new(OUT)))?;
        let written = Guest::sole(&mut state.memory).read::<4>(Va::new(OUT))?;
        if access & QUERY_ANY == 0 {
            prop_assert_eq!((answer, written), (Answer::fail(WinError::ACCESS_DENIED, FALSE), [0; 4]));
        } else {
            prop_assert_eq!((answer, written), (Answer::new(TRUE), STILL_ACTIVE.to_le_bytes()));
        }
        prop_assert_eq!(get_exit_code_thread(&mut state, (Handle(1), Va::new(OUT)))?, Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
}
