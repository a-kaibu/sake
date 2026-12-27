//! 時計の割り込みの格子の性質。

use std::num::{NonZeroU32, NonZeroU64};

use kome::Instant;
use proptest::prelude::*;

use super::{Lapse, Past, Periods, filetime_at, TICK_PHASE_NANOS, expiry_nanos, interrupt_at_or_after, passed_nanos, return_words_64, tick_count_millis, time_millis};

proptest! {
    #[test]
    fn the_next_due_time_follows_the_cycle(due in 0u64..1 << 40, late in 0u64..1 << 40, period in 1u64..1 << 30) {
        let after = due.saturating_add(late);
        let period = NonZeroU64::new(period).unwrap_or(NonZeroU64::MIN);
        let next = Lapse { due, period, after }.next_due();
        prop_assert!(next > after && next.saturating_sub(after) <= period.get());
        prop_assert_eq!(next.saturating_sub(due).checked_rem(period.get()), Some(0));
    }

    #[test]
    fn a_past_moment_is_earlier_on_the_wall(wall in 1_000_000_000_000u64.., now: u32, back: u32) {
        let now = u64::from(now).saturating_add(u64::from(back));
        let at = now.saturating_sub(u64::from(back));
        prop_assert_eq!(filetime_at(Past { wall, now, at }), wall.saturating_sub(u64::from(back) / 100));
        prop_assert_eq!(filetime_at(Past { wall, now, at: now }), wall);
    }

    /// 最も細かい要求が間隔を決め、取り消すと戻る。
    #[test]
    fn the_finest_request_sets_the_interval(periods in proptest::collection::vec(1_u32..40, 0..6)) {
        let mut held = Periods::default();
        let asked: Vec<NonZeroU32> = periods.iter().filter_map(|millis| NonZeroU32::new(*millis)).collect();
        for &period in &asked {
            prop_assert_eq!(held.request(period), Some(()));
        }
        let finest = periods.iter().min().map(|millis| u64::from(*millis).saturating_mul(1_000_000));
        prop_assert_eq!(held.interval_nanos().get(), finest.map_or(15_625_000, |nanos| nanos.min(15_625_000)));
        for &period in &asked {
            prop_assert_eq!(held.withdraw(period), Some(()));
        }
        prop_assert_eq!(held.withdraw(NonZeroU32::MIN), None);
        prop_assert_eq!(held.interval_nanos().get(), 15_625_000);
    }

    /// 期限の通知は期限以後、待ちの解ける時刻は期限より後、過ぎた割り込みは今以前で、どれも格子の上。
    #[test]
    fn expiries_land_on_the_grid(now in 0_u64..u64::MAX / 2, millis in any::<u32>(), interval in 1_u64..20_000_000) {
        let step = NonZeroU64::new(interval).unwrap_or(NonZeroU64::MIN);
        let held = Periods::default();
        let due = now.saturating_add(u64::from(millis).saturating_mul(1_000_000));
        prop_assert!(held.wake_after(Instant::from_nanos(now), millis).nanos() > due);
        prop_assert!(held.expiry(Instant::from_nanos(due)).nanos() >= due);
        let next = expiry_nanos(now, step);
        prop_assert!(next >= now && next.saturating_add(TICK_PHASE_NANOS) % step == 0);
        let passed = passed_nanos(now, step);
        prop_assert!(passed <= now && (passed == 0 || passed.saturating_add(TICK_PHASE_NANOS) % step == 0));
    }

    /// ミリ秒と戻り語は時刻の下の桁をつなぐ。
    #[test]
    fn counts_follow_the_clock(now in any::<u64>()) {
        let at = Instant::from_nanos(now);
        prop_assert_eq!(u64::from(time_millis(at)), (now / 1_000_000) % (1 << 32));
        let count = tick_count_millis(at);
        prop_assert!(count <= (now / 1_000_000).saturating_add(1));
        prop_assert!(interrupt_at_or_after(at).saturating_mul(15_625_000) >= now);
        let (low, high) = return_words_64(count);
        prop_assert_eq!(u64::from(high) << 32 | u64::from(low), count);
    }
}
