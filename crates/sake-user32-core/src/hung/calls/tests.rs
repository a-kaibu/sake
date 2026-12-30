//! IsHungAppWindow の性質。

use kome::{Instant, ThreadId};
use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::{Reads, View, is_hung_app_window};
use crate::hung::Read;
use crate::testing::{no_strays, windows_of};

/// どのスレッドも時刻 0 に読んだ。
struct Started;

impl Reads for Started {
    fn read(&self, _: ThreadId) -> Option<Read> {
        Some(Read::at(Instant::from_nanos(0)))
    }
}

proptest! {
    /// 5 秒を過ぎたウィンドウだけが応えない。デスクトップは応える。
    #[test]
    fn a_thread_hangs_after_five_quiet_seconds(now in 0u64..20_000_000_000, desktop in any::<bool>()) {
        let windows = windows_of(&[(Hwnd(8), 1)]);
        let view = View { windows: &windows, strays: no_strays(), desktop: Hwnd(4), reads: &Started, now: Instant::from_nanos(now) };
        let answer = is_hung_app_window(view, (Hwnd(if desktop { 4 } else { 8 }),));
        prop_assert_eq!(answer.ok().map(|answer| answer.value), Some(u32::from(!desktop && now > 5_000_000_000)));
    }
}
