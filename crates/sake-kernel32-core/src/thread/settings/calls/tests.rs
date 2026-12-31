//! 設定の関数を偽の触る所で呼ぶ。

use proptest::prelude::*;
use sake_winapi::args::{PriorityNumber, Bool32, Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{Portable, WordOut};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::class::{get_priority_class, set_priority_class};
use super::{Owners, get_current_thread_stack_limits, get_error_mode, get_process_priority_boost, get_thread_error_mode, get_thread_priority_boost, set_error_mode, set_process_priority_boost, set_thread_error_mode, set_thread_execution_state, set_thread_priority_boost, set_thread_stack_guarantee};
use crate::handles::Object;
use crate::testing::Bytes;
use crate::thread::access::{CURRENT_PROCESS, CURRENT_THREAD};
use crate::thread::settings::{Habits, Settings};

const OUT: u32 = 0x2_0000;
const SPAN: (u32, u32) = (0x10_0000, 0x20_0000);

struct State {
    memory: Bytes,
    settings: Settings,
    habits: Habits,
}

impl Owners for State {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn object(&self, _: Handle) -> Option<Object> {
        None
    }

    fn elevated(&self) -> bool {
        false
    }

    fn settings(&mut self) -> &mut Settings {
        &mut self.settings
    }

    fn caller(&self) -> Result<u32, Halt> {
        Ok(7)
    }

    fn habits(&mut self, id: u32) -> Option<&mut Habits> {
        (id == 7).then_some(&mut self.habits)
    }

    fn set_boosts_disabled(&mut self, disabled: bool) {
        self.habits.set_boost_disabled(disabled);
    }

    fn stack_span(&mut self) -> Result<(u32, u32), Halt> {
        Ok(SPAN)
    }
}

fn state() -> State {
    State { memory: Bytes::default(), settings: Settings::START, habits: Habits::START }
}

fn word(state: &mut State, at: u32) -> u32 {
    u32::from_le_bytes(state.guest().read(Va::new(at)).unwrap())
}

proptest! {
    #[test]
    fn the_error_modes_are_kept(mode in 0_u32..4) {
        let mut state = state();
        prop_assert_eq!(set_error_mode(&mut state, (Flags(mode),)), Ok(Answer::new(0)));
        prop_assert_eq!(get_error_mode(&mut state, ()), Ok(Answer::new(mode)));
        prop_assert_eq!(set_thread_error_mode(&mut state, (Flags(mode), Va::new(OUT))), Ok(Answer::new(1)));
        prop_assert_eq!(word(&mut state, OUT), 0);
        prop_assert_eq!(get_thread_error_mode(&mut state, ()), Ok(Answer::new(mode)));
        let refused = set_thread_error_mode(&mut state, (Flags(0x10), Va::new(0)));
        prop_assert_eq!(refused, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }

    #[test]
    fn the_boost_is_answered_for_the_process_and_the_thread(disabled in any::<bool>()) {
        let mut state = state();
        let asked = Bool32(u32::from(disabled));
        prop_assert_eq!(set_process_priority_boost(&mut state, (CURRENT_PROCESS, asked)), Ok(Answer::new(1)));
        prop_assert_eq!(get_process_priority_boost(&mut state, (CURRENT_PROCESS, Va::new(OUT))), Ok(Answer::new(1)));
        prop_assert_eq!(word(&mut state, OUT), u32::from(disabled));
        prop_assert_eq!(set_thread_priority_boost(&mut state, (CURRENT_THREAD, asked)), Ok(Answer::new(1)));
        prop_assert_eq!(get_thread_priority_boost(&mut state, (CURRENT_THREAD, Va::new(OUT))), Ok(Answer::new(1)));
        prop_assert_eq!(word(&mut state, OUT), u32::from(disabled));
        let other = set_process_priority_boost(&mut state, (Handle(4), asked));
        prop_assert_eq!(other, Ok(Answer::fail(WinError::INVALID_HANDLE, 0)));
    }

    #[test]
    fn the_execution_state_answers_the_one_before(asked in any::<u32>()) {
        let mut state = state();
        let mut expected = Habits::START;
        let answer = set_thread_execution_state(&mut state, (Flags(asked),));
        let wanted = match expected.request(asked) {
            Some(before) => Answer::new(before),
            None => Answer::fail(WinError::INVALID_PARAMETER, 0),
        };
        prop_assert_eq!(answer, Ok(wanted));
    }

    #[test]
    fn the_guarantee_grows_and_the_limits_are_written(asked in 0_u32..0x8000) {
        let mut state = state();
        state.memory.put(OUT, &asked.to_le_bytes());
        prop_assert_eq!(set_thread_stack_guarantee(&mut state, (Va::new(OUT),)), Ok(Answer::new(1)));
        prop_assert_eq!(word(&mut state, OUT), 0);
        prop_assert!(state.habits.guarantee >= asked);
        let low = WordOut::from_slot(u64::from(OUT), Word::Narrow).unwrap();
        let high = WordOut::from_slot(u64::from(OUT) + 4, Word::Narrow).unwrap();
        prop_assert_eq!(get_current_thread_stack_limits(&mut state, (low, high)), Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut state, OUT), SPAN.0);
    }

    #[test]
    fn a_class_is_read_back(class in prop::sample::select(vec![0x40_u32, 0x4000, 0x20, 0x8000, 0x80])) {
        let mut state = state();
        let set = set_priority_class(&mut state, (CURRENT_PROCESS, PriorityNumber(class)));
        prop_assert_eq!(set.map(|answer| answer.value).ok(), Some(1));
        prop_assert_eq!(get_priority_class(&mut state, (CURRENT_PROCESS,)).map(|answer| answer.value).ok(), Some(class));
        let odd = set_priority_class(&mut state, (CURRENT_PROCESS, PriorityNumber(3)));
        prop_assert_eq!(odd, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }
}
