use core::time::Duration;
use proptest::prelude::*;
use super::{Time, WallClock, stamp};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// Linux の粗い時計の境の前後と、マイクロ秒より細かい端数もそのまま残る。
    #[test]
    fn apfs_keeps_the_full_wall_clock_precision(
        seconds in any::<u32>(),
        nanos in prop_oneof![0..1_000_000_000_u32, Just(3_999_900), Just(4_000_000), Just(8_000_100)],
    ) {
        let elapsed = Duration::new(u64::from(seconds), nanos);
        let at = stamp(WallClock::from_unix_time(elapsed, -540));
        prop_assert_eq!(at.seconds, i64::from(seconds));
        prop_assert_eq!(at.nanos, nanos.saturating_sub(nanos % 100));
        prop_assert_eq!(stamp(WallClock { utc: 0, bias: 60 }), Time::default());
    }
}
