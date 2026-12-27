//! SetTimer と KillTimer を任意の順で呼んだときの性質。

use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::{Point, Rect};
use sake_host::screen::Screen;
use sake_text::Wide;
use sake_winapi::args::{Hwnd, Millis};
use sake_winapi::guest::Va;
use sake_winapi::error::WinError;
use sake_winapi::portable::{CodeAt, LongPtr};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Timing, kill_timer, set_timer, timer_reply};
use crate::cases::User32Case;
use crate::stray::Handles;
use crate::testing::thread_of;
use crate::timers::TimerTable;
use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;

/// 呼んだスレッドのウィンドウ、別のスレッドのウィンドウ、無い番号、一覧の番号、IME のウィンドウの番号。
const OWN: Hwnd = Hwnd(2);
const OTHERS: Hwnd = Hwnd(4);
const GONE: Hwnd = Hwnd(6);
const LIST: Hwnd = Hwnd(8);
const IME: Hwnd = Hwnd(10);

struct Held;

impl Handles for Held {
    fn combo_list(&self, hwnd: Hwnd) -> bool {
        hwnd == LIST
    }

    fn ime_window(&self, hwnd: Hwnd) -> bool {
        hwnd == IME
    }
}

/// 二つのスレッドのウィンドウがある表。
fn windows() -> Windows {
    let mut windows = Windows::default();
    let mut surfaces = WindowSurfaces::new(Screen::Xga);
    let at = Rect { left: 0, top: 0, right: 1, bottom: 1 }.wrapped(Point { x: 0, y: 0 });
    for (hwnd, thread) in [(OWN, 1), (OTHERS, 2)] {
        let new = NewWindow { atom: 0xC001, thread: thread_of(thread), proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible: false, text: Wide::default(), life: Life::Alive, family: Family::Top, children: Vec::new() };
        windows.open(&mut surfaces, hwnd, new);
    }
    windows
}

/// 呼んだスレッド 1 の借りる状態。
fn state<'a>(timers: &'a mut TimerTable, windows: &'a Windows, wide: bool) -> Timing<'a, u8, Held> {
    Timing { timers, windows, handles: Held, queue: None, thread: thread_of(1), now: kome::Instant::ZERO, wide }
}

proptest! {
    /// 置く・外すの答えは、置いてあるタイマの組の模型と一致し、扱えないウィンドウでは何も変えない。
    #[test]
    fn set_and_kill_agree_with_the_table(ops in prop::collection::vec((any::<bool>(), 0..6usize, 0..3u64, any::<bool>()), 0..40)) {
        let windows = windows();
        let mut timers = TimerTable::default();
        let mut model: Vec<(Hwnd, u64)> = Vec::new();
        for (set, which, id, wide) in ops {
            let hwnd = [Hwnd(0), OWN, OTHERS, GONE, LIST, IME].get(which).copied().unwrap_or(IME);
            let got = if set {
                set_timer(state(&mut timers, &windows, wide), (hwnd, LongPtr(id), Millis(5), CodeAt::narrow(Va::new(0x40_0000))))
            } else {
                kill_timer(state(&mut timers, &windows, wide), (hwnd, LongPtr(id)))
            };
            if hwnd == LIST || hwnd == IME {
                let case = if hwnd == LIST { User32Case::ComboListWindow } else { User32Case::ImeWindowOtherUse };
                prop_assert_eq!(got, Err(Halt::Refused(case.into())));
            } else if hwnd == GONE || (!set && hwnd == OTHERS && !windows.contains_key(&OTHERS)) {
                prop_assert_eq!(got, Ok(Answer::fail(WinError::INVALID_WINDOW_HANDLE, 0)));
            } else if set && hwnd == OTHERS {
                prop_assert_eq!(got, Err(Halt::Refused(User32Case::OtherThreadWindowTimer.into())));
            } else if set {
                // スレッドのタイマは、置いてある番号でなければ新しい番号になる。
                let placed = timers.last().map(|timer| timer.id);
                let placed = if hwnd == Hwnd(0) && !model.contains(&(hwnd, id)) { placed.unwrap_or_default() } else { id };
                if !model.contains(&(hwnd, placed)) {
                    model.push((hwnd, placed));
                }
                let reply = timer_reply(hwnd, placed);
                let want = if wide { Answer::wide(None, reply) } else { Answer::new(u32::try_from(reply).unwrap_or_default()) };
                prop_assert_eq!(got, Ok(want));
            } else {
                let had = model.contains(&(hwnd, id));
                model.retain(|key| *key != (hwnd, id));
                prop_assert_eq!(got, Ok(Answer::new(if had { TRUE } else { FALSE })));
            }
            prop_assert_eq!(timers.len(), model.len());
        }
    }
}
