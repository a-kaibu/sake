//! ウィンドウの持ち主の照会の性質。

use kome::ThreadId;
use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::{GetWindowThreadProcessId, Numbers, View};
use crate::testing::{guest_of, memory_at, no_strays, thread_of, windows_of};
use crate::windowstate::ImeThreads;

/// IME のウィンドウの無い状態。
struct NoIme;

impl ImeThreads for NoIme {
    fn ime_thread(&self, _: Hwnd) -> Option<ThreadId> {
        None
    }

    fn default_ime(&self, _: ThreadId) -> Option<Hwnd> {
        None
    }
}

proptest! {
    #[test]
    fn a_window_answers_its_thread_and_process(number in 1_u32..1000, process in any::<u32>(), thread in any::<u32>()) {
        let windows = windows_of(&[(Hwnd(0x1_0000), number)]);
        let mut memory = memory_at(0x2_0000, &[0]);
        let view = View { windows: &windows, strays: no_strays(), ime: &NoIme, guest: guest_of(&mut memory) };
        let Ok(Step::Ask(ids, out)) = GetWindowThreadProcessId::start(view, (Hwnd(0x1_0000), Va::new(0x2_0000))) else { panic!("尋ねる") };
        prop_assert_eq!(ids.0, thread_of(number));
        let view = View { windows: &windows, strays: no_strays(), ime: &NoIme, guest: guest_of(&mut memory) };
        let Ok(Step::Done(answer)) = GetWindowThreadProcessId::resume(view, out, Numbers { process, thread }) else { panic!("答える") };
        prop_assert_eq!(answer.value, thread);
        prop_assert_eq!(guest_of(&mut memory).words::<1>(Va::new(0x2_0000)).expect("読める"), [process]);
    }
}
