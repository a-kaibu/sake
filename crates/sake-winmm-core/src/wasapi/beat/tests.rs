//! 知らせの時計の試験。

use kome::Instant;

use super::{Beat, PERIOD_NANOS, TAIL};

proptest::proptest! {
    #[test]
    fn a_beat_runs_on_the_grid_and_trails_after_a_stop(begin in 0u64..1_000_000_000, played in 1u64..100) {
        let at = |line: u64| Instant::from_nanos(begin.wrapping_div(PERIOD_NANOS).wrapping_add(line).wrapping_mul(PERIOD_NANOS));
        let mut beat = Beat::Still;
        beat.stop(at(0));
        proptest::prop_assert!(!beat.due(at(3)));
        proptest::prop_assert_eq!(beat.next(), None);
        beat.start(at(0));
        for line in 1..=played {
            proptest::prop_assert_eq!(beat.next(), Some(at(line)));
            let due = beat.due(at(line));
            let again = beat.due(at(line));
            proptest::prop_assert!(due && !again);
        }
        beat.stop(at(played));
        let mut signals = 0u64;
        for line in played.wrapping_add(1)..played.wrapping_add(TAIL.wrapping_mul(2)) {
            signals = signals.wrapping_add(u64::from(beat.due(at(line))));
        }
        proptest::prop_assert_eq!(signals, TAIL);
        proptest::prop_assert_eq!(beat.next(), None);
    }
}
