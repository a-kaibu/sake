//! 輪の知らせる、数を数える口。

#[cfg(test)]
mod common;

#[cfg(test)]
mod signals {
    use proptest::prelude::*;

    use crate::common;
    use sake_files::{Counting, Status};

    proptest! {
        #[test]
        fn a_held_counter_counts_signals(initial in any::<u32>(), signals in 0_u32..8, closed in any::<bool>()) {
            let mut files = common::files().unwrap();
            let fd = files.counter(initial, Counting::Whole, Status::NONBLOCK, false).unwrap();
            let held = files.hold_counter(fd).unwrap();
            let other = files.duplicate(fd, 0.., false).unwrap();
            if closed {
                files.close(fd).unwrap();
            }
            for _ in 0..signals {
                files.signal_counter(held).unwrap();
            }
            let total = u64::from(initial).saturating_add(u64::from(signals));
            prop_assert_eq!(files.take_count(other).ok(), (total > 0).then_some(total));
            files.unhold(held).unwrap();
        }
    }
}
