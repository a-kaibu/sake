use proptest::prelude::*;

use super::{Deadline, FOREVER, NOW, Semaphore, Waited, expired, later};

#[test]
fn a_negative_value_makes_nothing() {
    assert_eq!(Semaphore::new(-1), None);
    assert!(Semaphore::new(0).is_some());
}

#[test]
fn a_woken_waiter_takes_and_a_late_one_gives_back() {
    let Some(mut semaphore) = Semaphore::new(0) else { return assert!(Semaphore::new(0).is_some()) };
    assert_eq!(semaphore.wait(1, false), Waited::Blocked);
    assert_eq!(semaphore.wait(2, false), Waited::Blocked);
    assert!(semaphore.signal());
    assert_eq!(semaphore.wait(2, false), Waited::Blocked);
    assert_eq!(semaphore.wait(1, false), Waited::Taken);
    assert_eq!(semaphore.wait(2, true), Waited::TimedOut);
    assert!(!semaphore.signal());
    assert!(semaphore.idle());
}

proptest! {
    #[test]
    fn a_deadline_passes_when_the_clock_reaches_it(deadline: u64, now: u64) {
        prop_assert_eq!(expired(Deadline(deadline), now), deadline == NOW.0 || (deadline != FOREVER.0 && now >= deadline));
    }

    #[test]
    fn a_later_time_is_counted_from_its_base(when: u64, delta: i64, now in 1u64..u64::MAX) {
        let after = later(Deadline(when), delta, now);
        if when == FOREVER.0 {
            prop_assert_eq!(after, FOREVER);
        } else {
            let base = if when == NOW.0 { now } else { when };
            prop_assert_eq!(after, Deadline(base.saturating_add_signed(delta).max(1)));
        }
    }

    #[test]
    fn the_value_counts_the_waits_and_signals(start in 0i64..4, steps in proptest::collection::vec((0u64..3, 0u8..3), 0..40)) {
        let Some(mut semaphore) = Semaphore::new(start) else { return Err(TestCaseError::fail("作れない")) };
        let (mut taken, mut signalled) = (0i64, 0i64);
        for (thread, step) in steps {
            if step == 0 {
                signalled = signalled.wrapping_add(1);
                semaphore.signal();
            } else if semaphore.wait(thread, step == 2) == Waited::Taken {
                taken = taken.wrapping_add(1);
            }
            let held = i64::try_from(semaphore.woken.len()).unwrap_or(i64::MAX);
            let waiting = i64::try_from(semaphore.waiting.len()).unwrap_or(i64::MAX);
            prop_assert_eq!(semaphore.value, start.wrapping_add(signalled).wrapping_sub(taken).wrapping_sub(held).wrapping_sub(waiting));
            prop_assert_eq!(semaphore.value.min(0), waiting.wrapping_neg());
            prop_assert_eq!(semaphore.idle(), semaphore.value >= start);
        }
    }
}
