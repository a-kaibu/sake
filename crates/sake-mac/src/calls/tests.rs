use core::time::Duration;
use super::{Time, WallClock, stamp};

/// Linux の粗い時計の境の前後と、マイクロ秒より細かい端数もそのまま残る。
#[test]
fn apfs_keeps_the_full_wall_clock_precision() {
    let at = |nanos| stamp(WallClock::from_unix_time(Duration::from_nanos(nanos), -540));
    assert_eq!(at(3_999_900), Time { seconds: 0, nanos: 3_999_900 });
    assert_eq!(at(4_000_000), Time { seconds: 0, nanos: 4_000_000 });
    assert_eq!(at(1_008_000_100), Time { seconds: 1, nanos: 8_000_100 });
    assert_eq!(stamp(WallClock { utc: 0, bias: 60 }), Time::default());
}
