//! 時刻の口 (`timerfd`) を記述子で使う。

use core::cell::Cell;

use proptest::prelude::*;
use sake_files::store::InMemory;
use sake_files::{Arming, Counting, Due, Files, Identity, Moment, Process, Rules, Start, Status, Time, Timeline};

const USER: Identity = Identity { user: 1000, group: 1000 };

fn files() -> Files<InMemory> {
    Files::new(Rules::LINUX, Start { process: Process(2), identity: USER, root: USER, mode: 0o700, mask: 0, descriptors: 8, now: Time::default() }, InMemory::new(1 << 20))
}

const fn at(steady: u64) -> Moment {
    Moment { steady, wall: steady }
}

proptest! {
    #[test]
    fn the_earliest_armed_clock_rings(first in 1_u64..1000, second in 1_u64..1000, passed in 0_u64..2000) {
        let mut files = files();
        let one = files.alarm(Timeline::Steady, Status::default(), false).unwrap();
        let other = files.alarm(Timeline::Wall, Status::default(), false).unwrap();
        let event = files.counter(0, Counting::Whole, Status::default(), false).unwrap();
        prop_assert!(!files.adds(one) && files.adds(event));
        prop_assert_eq!(files.next_alarm(|| at(0)), None);
        files.arm(one, at(0), Arming { due: Due::After(first), every: 0 }).unwrap();
        files.arm(other, at(0), Arming { due: Due::At(second), every: 0 }).unwrap();
        prop_assert_eq!(files.next_alarm(|| at(0)), Some(first.min(second)));
        prop_assert_eq!(files.pass_alarms(|| at(passed)), passed >= first.min(second));
        let (left_one, left_other) = (files.remaining(one, at(passed)).unwrap().value, files.remaining(other, at(passed)).unwrap().value);
        prop_assert_eq!((left_one, left_other), (first.saturating_sub(passed), second.saturating_sub(passed)));
        prop_assert!(files.remaining(event, at(passed)).is_err());
    }
}

proptest! {
    #[test]
    fn a_signal_descriptor_reads_what_is_pending(mask: u64, other: u64, pending: u64) {
        let mut files = files();
        let fd = files.signals(mask, Status::default(), false).unwrap();
        prop_assert_eq!(files.signal_mask(fd), Some(mask));
        files.notice_signals(pending);
        prop_assert_eq!(files.ready(fd).unwrap().read, mask & pending != 0);
        prop_assert!(!files.ready(fd).unwrap().write && !files.adds(fd));
        files.set_signal_mask(fd, other).unwrap();
        prop_assert_eq!(files.ready(fd).unwrap().read, other & pending != 0);
        let event = files.counter(0, Counting::Whole, Status::default(), false).unwrap();
        prop_assert_eq!(files.signal_mask(event), None);
        prop_assert!(files.set_signal_mask(event, mask).is_err());
    }
}

#[test]
fn a_clock_is_read_only_for_timer_descriptors() {
    let mut files = files();
    files.counter(0, Counting::Whole, Status::default(), false).unwrap();
    files.signals(1, Status::default(), false).unwrap();
    let read = Cell::new(0);
    let clock = || {
        read.set(read.get() + 1);
        at(0)
    };
    assert!(!files.pass_alarms(clock));
    assert_eq!((files.next_alarm(clock), read.get()), (None, 0));
    files.alarm(Timeline::Steady, Status::default(), false).unwrap();
    assert_eq!((files.next_alarm(clock), read.get()), (None, 1));
}
