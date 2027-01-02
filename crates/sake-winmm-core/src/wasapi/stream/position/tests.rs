//! 再生位置の試験。

use kome::Instant;

use super::Position;

proptest::proptest! {
    #[test]
    fn a_position_moves_with_time_and_stops_at_the_end(written in 1_u32..100_000, millis in 0_u64..5_000, taken in 0_u64..200_000) {
        let at = |millis: u64| Instant::from_nanos(millis.saturating_mul(1_000_000));
        let mut position = Position::new(48_000);
        position.wrote(at(0), written);
        proptest::prop_assert_eq!(position.at(at(millis)), 0);
        position.start(at(0));
        let moved = millis.saturating_mul(48).min(u64::from(written));
        proptest::prop_assert_eq!(position.at(at(millis)), moved);
        position.stop(at(millis), taken);
        let stopped = moved.max(taken.min(u64::from(written)));
        proptest::prop_assert_eq!(position.at(at(millis.saturating_add(1_000))), stopped);
        // 尽きた後に返した分は、返した時から進む。
        position.start(at(10_000));
        position.wrote(at(20_000), 480);
        proptest::prop_assert_eq!(position.at(at(20_000)), u64::from(written));
        proptest::prop_assert_eq!(position.at(at(20_010)), u64::from(written).saturating_add(480));
        position.clear();
        proptest::prop_assert_eq!(position.at(at(30_000)), 0);
    }
}
