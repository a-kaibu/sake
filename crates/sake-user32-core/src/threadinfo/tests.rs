//! `GetGUIThreadInfo` の性質。

use kome::ThreadId;
use proptest::prelude::*;
use sake_kernel32_core::handles::ThreadIds;
use sake_winapi::args::{Hwnd, ThreadNumber};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::TRUE;

use super::{Queued, Threads, View, get_gui_thread_info, with_queue};
use crate::caret::Caret;
use crate::cases::User32Case;
use crate::focus::Focused;
use crate::testing::{guest_of, memory_at, thread_of, windows_in};
use crate::window::Family;

const INFO: u32 = 0x0001_0000;
const WINDOW: Hwnd = Hwnd(0x1001_0000);

struct One;

impl ThreadIds for One {
    fn thread_with_id(&self, id: u32) -> Option<ThreadId> {
        (id == 1 || id == 2).then(|| thread_of(id))
    }
}

impl Focused for One {
    fn focus(&self, _: ThreadId) -> Option<Hwnd> {
        Some(WINDOW)
    }
}

impl Queued for One {
    fn queued(&self, thread: ThreadId) -> bool {
        thread == thread_of(1)
    }
}

impl Threads for One {
    fn caret(&self, _: ThreadId) -> Result<Caret, User32Case> {
        Ok(Caret::default())
    }
}

proptest! {
    /// 番号 0 と前面のスレッドの番号は、同じ欄を書く。
    #[test]
    fn the_fields_of_the_front_thread(named in any::<bool>(), active in any::<bool>()) {
        let windows = windows_in([(WINDOW, 1, Family::Top, Vec::new())]);
        let mut memory = memory_at(INFO, &[48]);
        let view = View { ids: &One, current: thread_of(1), threads: &One, windows: &windows, active: active.then_some(WINDOW), capture: None, coming: false, front: Some(WINDOW), guest: guest_of(&mut memory) };
        prop_assert!(get_gui_thread_info(view, (ThreadNumber(u32::from(named)), Va::new(INFO))) == Ok(Answer::new(TRUE)));
        let word = |at: u32| u32::from_le_bytes([0, 1, 2, 3].map(|byte| memory.get(&INFO.wrapping_add(at).wrapping_add(byte)).copied().unwrap_or(0)));
        let told = if active { WINDOW.0 } else { 0 };
        prop_assert!(word(8) == told);
        prop_assert!(word(12) == WINDOW.0 && word(16) == 0 && word(28) == 0 && word(44) == 0);
    }
    /// 呼んだスレッドは列が無くても答え、他のスレッドは列が要る。
    #[test]
    fn another_thread_needs_a_queue(current in 1_u32..3, id in 0_u32..4) {
        let found = with_queue(&One, &One, thread_of(current), id);
        let expected = (id == 1 || (id == 2 && current == 2)).then(|| thread_of(id));
        prop_assert!(found == expected);
    }
}
