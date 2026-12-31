//! 列の状態を尋ねる関数の性質。

use kome::{Instant, ObjectId};
use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Operation, Step};

use sake_gdi32_core::surface::Area;
use super::{Asking, GetQueueStatus, Seen, View, painted_noticed};
use crate::changes::{QS_KEY, QS_PAINT, QS_TIMER};
use crate::paints::Paints;
use crate::queue::{Queue, Queues};
use crate::queued::QueueAsk;
use crate::testing::{thread_of, visible_window};
use crate::timers::{Key, Setting, TimerTable};
use sake_geom::Point;

const WINDOW: Hwnd = Hwnd(2);

fn queue() -> Queue<()> {
    Queue::new(ObjectId::saved(1, core::num::NonZeroU32::MIN, kome::InstanceId::new(1)), Instant::from_nanos(0))
}

proptest! {
    /// 出せるタイマと更新の領域は、あるときだけ列の種類に数える。
    #[test]
    fn timers_and_updates_are_waiting(millis in 10..1000_u32, later: bool, dirty: bool) {
        let windows = visible_window(WINDOW, Point { x: 4, y: 4 });
        let mut paints = Paints::default();
        paints.open(WINDOW);
        if dirty && let Some(paint) = paints.get_mut(WINDOW) {
            paint.update.add(Area::at(Point { x: 0, y: 0 }, sake_geom::Size { width: 1, height: 1 }));
        }
        let mut timers = TimerTable::default();
        timers.set(Key { thread: thread_of(1), hwnd: WINDOW.0, id: 1 }, Setting { millis, proc_addr: 0 }, Instant::from_nanos(0));
        let now = Instant::from_nanos(if later { u64::from(millis).saturating_mul(1_000_000) } else { 0 });
        let queue = queue();
        let seen = Seen { queue: &queue, timers: &timers, windows: &windows, paints: &paints, thread: thread_of(1), now };
        let expected = if later { QS_TIMER } else { 0 } | if dirty { QS_PAINT } else { 0 };
        prop_assert_eq!(seen.waiting(), expected);
        prop_assert_eq!(seen.fresh(), expected);
    }

    #[test]
    fn noticing_clears_only_the_fresh_mark(dirty: bool, thread in 1..3_u32) {
        let windows = visible_window(WINDOW, Point { x: 4, y: 4 });
        let mut paints = Paints::default();
        paints.open(WINDOW);
        if dirty && let Some(paint) = paints.get_mut(WINDOW) {
            paint.update.add(Area::at(Point { x: 0, y: 0 }, sake_geom::Size { width: 1, height: 1 }));
        }
        painted_noticed(&windows, &mut paints, thread_of(thread));
        let paint = paints.get(WINDOW);
        prop_assert_eq!(paint.is_some_and(|paint| paint.update.fresh()), dirty && thread != 1);
        prop_assert_eq!(paint.is_some_and(|paint| !paint.update.is_empty()), dirty);
    }

    #[test]
    fn an_unknown_kind_is_refused(extra in prop_oneof![Just(0x200_u32), Just(0x8000_u32)], awaited: bool) {
        let windows = visible_window(WINDOW, Point { x: 4, y: 4 });
        let (mut queues, mut paints, timers) = (Queues::default(), Paints::default(), TimerTable::default());
        queues.insert(thread_of(1), queue());
        let view = View { queues: &mut queues, timers: &timers, windows: &windows, paints: &mut paints, thread: thread_of(1), now: Instant::from_nanos(0), awaited };
        let start = GetQueueStatus::<()>::resume(view, Asking::Opened(extra), ());
        prop_assert!(matches!(start, Ok(Step::Ask(QueueAsk::Overdue, Asking::Due(_)))));
        let view = View { queues: &mut queues, timers: &timers, windows: &windows, paints: &mut paints, thread: thread_of(1), now: Instant::from_nanos(0), awaited };
        let done = GetQueueStatus::<()>::resume(view, Asking::Due(extra | QS_KEY), ());
        let refused: Step<QueueAsk, Asking> = Step::Done(Answer::fail(WinError::INVALID_FLAGS, 0));
        prop_assert_eq!(done.ok().map(|step| matches!((step, &refused), (Step::Done(a), Step::Done(b)) if a == *b)), Some(true));
    }
}
