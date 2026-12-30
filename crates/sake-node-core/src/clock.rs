//! 保存した時刻から続ける時計。

use kome::Instant;

/// 単調な時計がある読み (`since`) を示したときに時刻 `from` を指し、そこから同じ速さで進む時計。初めは単調な時計そのもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shifted {
    since: u64,
    from: u64,
}

/// 単調な時計の読み (ナノ秒)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Reading(pub u64);

impl Shifted {
    /// 単調な時計が `now` を示す今、時刻 `at` を指す時計。
    ///
    /// # 契約
    /// - 後: `now` での時刻が `at` @test(a_resumed_clock_goes_on_from_its_time_at_the_same_speed)
    #[must_use]
    pub const fn starting(now: Reading, at: Instant) -> Shifted {
        Shifted { since: now.0, from: at.nanos() }
    }

    /// 単調な時計が `now` を示すときの時刻。
    ///
    /// # 契約
    /// - 後: 始めた時刻に、始めてから進んだ分を足した時刻 (u64 の終わりで止まる) @test(a_resumed_clock_goes_on_from_its_time_at_the_same_speed)
    #[must_use]
    pub const fn at(self, now: Reading) -> Instant {
        Instant::from_nanos(now.0.saturating_sub(self.since).saturating_add(self.from))
    }

    /// 時刻 `at` になるときの、単調な時計の読み。
    ///
    /// # 契約
    /// - 後: 過ぎた時刻なら始めたときの読みより後にならない。先の時刻なら、その読みでの [`Shifted::at`] が `at` @test(a_resumed_clock_goes_on_from_its_time_at_the_same_speed)
    #[must_use]
    pub const fn reading(self, at: Instant) -> Reading {
        Reading(at.nanos().saturating_sub(self.from).saturating_add(self.since))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const SOME: std::ops::Range<u64> = 0..1 << 60;

    proptest! {
        #[test]
        fn a_resumed_clock_goes_on_from_its_time_at_the_same_speed(since in SOME, from in SOME, passed in SOME) {
            let clock = Shifted::starting(Reading(since), Instant::from_nanos(from));
            let later = Reading(since.saturating_add(passed));
            prop_assert_eq!(clock.at(later), Instant::from_nanos(from.saturating_add(passed)));
            prop_assert_eq!(clock.reading(clock.at(later)), later);
            prop_assert_eq!(clock.reading(Instant::from_nanos(from.saturating_sub(passed))), Reading(since));
            prop_assert_eq!(Shifted::default().at(later), Instant::from_nanos(later.0));
        }
    }
}
