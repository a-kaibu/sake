//! 再生の時刻と流れの番号の性質。

use proptest::prelude::*;

use super::{Running, numbered};

proptest! {
    #[test]
    fn a_running_song_moves_with_the_clock_and_stops_at_its_end(anchor in 0..1_u64 << 60, from in 0..1_u64 << 40, more in 0..1_u64 << 40, passed in 0..1_u64 << 41) {
        let song = Running { anchor, from, length: from.saturating_add(more) };
        let now = anchor.saturating_add(passed);
        prop_assert_eq!(song.position(now), from.saturating_add(passed.min(more)));
        prop_assert_eq!(song.end(), anchor.saturating_add(more));
        prop_assert_eq!(song.position(song.end()), song.length);
    }

    #[test]
    fn stream_numbers_are_apart(made in 0..1_000_000u32) {
        let first = numbered(made);
        prop_assert_eq!(first.and_then(|first| first.checked_rem(16)), Some(4));
        prop_assert!(first < numbered(made.saturating_add(1)));
        prop_assert_eq!(numbered(u32::MAX), None);
    }
}
