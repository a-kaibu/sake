//! 終了を止める理由の関数の性質。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;

use super::{View, shutdown_block_reason_create, shutdown_block_reason_destroy};
use crate::marks::WindowMarks;
use crate::testing::{guest_of, memory_at, no_strays, thread_of, windows_of};

const AT: u32 = 0x0001_0000;

proptest! {
    /// 除けるのは作ってある間だけで、作るのは何度でも TRUE。
    #[test]
    fn shutdown_reasons_follow_the_table(steps in proptest::collection::vec(any::<bool>(), 0..8)) {
        let windows = windows_of(&[(Hwnd(8), 1)]);
        let mut marks = WindowMarks::default();
        let mut memory = memory_at(AT, &[u32::from(b'x')]);
        let mut held = false;
        for create in steps {
            let view = View { windows: &windows, strays: no_strays(), thread: thread_of(1), marks: &mut marks, guest: guest_of(&mut memory) };
            let answer = if create {
                shutdown_block_reason_create(view, (Hwnd(8), Va::new(AT)))
            } else {
                shutdown_block_reason_destroy(view, (Hwnd(8),))
            };
            prop_assert_eq!(answer.ok().map(|answer| answer.value), Some(u32::from(create || held)));
            held = create;
        }
    }
}
