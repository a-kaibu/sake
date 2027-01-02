//! ファイルとディレクトリとパイプの時刻。今の時刻は OS の層が [`crate::Files::set_now`] で渡す。

use core::time::Duration;

use crate::Reading;

/// 1970 年 1 月 1 日 0 時 (UTC) からの時刻。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time {
    /// 秒。
    pub seconds: i64,
    /// 秒の中のナノ秒 (10 億より小さい)。
    pub nanos: u32,
}

impl Time {
    /// 1970 年 1 月 1 日 0 時から `distance` 後の時刻。
    ///
    /// # 契約
    /// - 後: 1970 年からの差が `distance` の時刻。秒が収まらなければ端の値 @test(a_time_keeps_its_distance_from_the_epoch)
    #[must_use]
    pub fn after_epoch(distance: Duration) -> Time {
        Time { seconds: sake_num::Clamped::clamped(distance.as_secs()), nanos: distance.subsec_nanos() }
    }

    /// 1970 年 1 月 1 日 0 時から `distance` 前の時刻。負の秒で、ナノ秒は 0 以上のまま。
    ///
    /// # 契約
    /// - 後: 1970 年からの差が `distance` の時刻。秒が収まらなければ端の値 @test(a_time_keeps_its_distance_from_the_epoch)
    #[must_use]
    pub fn before_epoch(distance: Duration) -> Time {
        let whole: i64 = sake_num::Clamped::clamped(distance.as_secs());
        match distance.subsec_nanos() {
            0 => Time { seconds: whole.saturating_neg(), nanos: 0 },
            nanos => Time { seconds: whole.saturating_neg().saturating_sub(1), nanos: NANOS.saturating_sub(nanos) },
        }
    }
}

/// 一秒のナノ秒。
const NANOS: u32 = 1_000_000_000;

/// 時刻の一つへの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stamp {
    /// 変えない。
    Keep,
    /// 今の時刻にする。
    Now,
    /// この時刻にする。
    At(Time),
}

/// 時刻を変える頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touch {
    /// 読んだ時刻。
    pub accessed: Stamp,
    /// 内容を変えた時刻。
    pub modified: Stamp,
}

impl Touch {
    /// どちらも今の時刻にする。
    pub const NOW: Touch = Touch { accessed: Stamp::Now, modified: Stamp::Now };
}

/// 一日の秒。
const DAY: i64 = 24 * 60 * 60;

/// ものの時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// 読んだ時刻。
    pub accessed: Time,
    /// 内容を変えた時刻。
    pub modified: Time,
    /// 内容か状態を変えた時刻。
    pub changed: Time,
    /// 作った時刻。
    pub born: Time,
}

impl Times {
    /// `now` に作ったものの時刻。
    ///
    /// # 契約
    /// - 後: 四つとも `now` @test(times_match_linux)
    pub(crate) const fn new(now: Time) -> Times {
        Times { accessed: now, modified: now, changed: now, born: now }
    }

    /// APFS が時刻を比べる順: 秒を符号無しで持つので、1970 年より前の時刻は、どれよりも後になる。
    pub(crate) const fn stored(time: Time) -> (u64, u32) {
        (time.seconds.cast_unsigned(), time.nanos)
    }

    /// 読んだことを残す。
    ///
    /// # 契約
    /// - 後: `Reading::Relative` なら、読んだ時刻が、変えた時刻のどちらかより新しくないか、一日以上前のときに `now` になる。`Reading::Always` ならいつも `now` @test(times_match_linux) @test(reading_leaves_the_time_as_mounted)
    pub(crate) fn note_read(&mut self, now: Time, reading: Reading) {
        let stale = match reading {
            Reading::Always => true,
            // (残すのは後で。[`crate::tree::Tree::look`])
            Reading::Deferred => false,
            Reading::Relative => self.accessed <= self.modified || self.accessed <= self.changed || now.seconds.saturating_sub(self.accessed.seconds) >= DAY,
        };
        if stale {
            self.accessed = now;
        }
    }

    /// 頼まれた時刻にする。
    ///
    /// # 契約
    /// - 後: 読んだ時刻と変えた時刻は `touch` の通り、状態を変えた時刻は `now` @test(touching_matches_linux)
    pub(crate) const fn touch(&mut self, touch: Touch, now: Time) {
        match touch.accessed {
            Stamp::Keep => {}
            Stamp::Now => self.accessed = now,
            Stamp::At(time) => self.accessed = time,
        }
        match touch.modified {
            Stamp::Keep => {}
            Stamp::Now => self.modified = now,
            Stamp::At(time) => self.modified = time,
        }
        self.changed = now;
    }

    /// 内容を変えたことを残す。
    ///
    /// # 契約
    /// - 後: 変えた時刻の二つが `now` @test(times_match_linux)
    pub(crate) const fn note_write(&mut self, now: Time) {
        self.modified = now;
        self.changed = now;
    }
}

#[cfg(test)]
mod tests {
    use super::{DAY, Time, Times};
    use crate::Reading;

    proptest::proptest! {
        #[test]
        fn a_time_keeps_its_distance_from_the_epoch(seconds in 0_u64..10_000_000_000, nanos in 0_u32..1_000_000_000) {
            let distance = core::time::Duration::new(seconds, nanos);
            let wanted = i128::try_from(distance.as_nanos()).unwrap();
            for (time, wanted) in [(Time::after_epoch(distance), wanted), (Time::before_epoch(distance), wanted.wrapping_neg())] {
                proptest::prop_assert_eq!(i128::from(time.seconds).wrapping_mul(1_000_000_000).wrapping_add(i128::from(time.nanos)), wanted);
                proptest::prop_assert!(time.nanos < 1_000_000_000);
            }
        }
    }

    /// 続けて読むと、relatime は一日たつまで初めの時刻のまま、strictatime は毎回新しくなる。
    #[test]
    fn reading_leaves_the_time_as_mounted() {
        let at = |seconds| Time { seconds, nanos: 0 };
        for (reading, kept) in [(Reading::Relative, [1, 1, 1, 1 + DAY]), (Reading::Always, [1, 2, DAY, 1 + DAY])] {
            let mut times = Times::new(at(0));
            for (now, kept) in [1, 2, DAY, 1 + DAY].into_iter().zip(kept) {
                times.note_read(at(now), reading);
                assert_eq!(times.accessed, at(kept), "{reading:?} {now}");
            }
        }
    }
}
