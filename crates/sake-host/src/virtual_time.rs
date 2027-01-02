//! 仮想の時計: 実時間ではなく、ゲストの代わりにした仕事 ([`Work`]) と眠りだけで進む時刻。
//!
//! 同じ実行ファイルと同じ入力からは毎回同じ時刻になる。実時間の無い実行 (継続ベンチと段階の検査) のホストが使う。

use kome::{Duration, Instant};

use sake_num::{Absent, OrAbsent as _};
use super::{WallClock, Work};

/// ゲストの命令一つにつき進める時間。sake の翻訳した実行が実ホストで一秒に進める命令の数 (NScripter の体験版で約 1 億) に
/// 合わせ、時刻で待つ繰り返し (フェード・ウェイト) の命令の数を実時間の実行と同じ程度にする。
pub const STEP: Duration = Duration::from_nanos(10);

/// 互換層がゲストの代わりに写した画素一つにつき進める時間。描く時間を数えないと、描き終わるたびに時刻を見て次を描くゲームが、
/// 仮想の一秒に何万回も画面の大きさの絵を写し続ける。
pub const PIXEL: Duration = Duration::from_nanos(1);

/// 仮想の時刻 (0 から始まる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VirtualTime(Instant);

impl VirtualTime {
    /// 時刻 0。
    pub const ZERO: VirtualTime = VirtualTime(Instant::ZERO);

    /// 今の時刻。
    ///
    /// # 契約
    /// - 後: 仕事と眠りで進んだ時刻 @test(virtual_time_moves_only_with_work_and_sleeps)
    #[must_use]
    pub const fn now(self) -> Instant {
        self.0
    }

    /// 今の壁時計。
    ///
    /// # 契約
    /// - 後: [`WallClock::FIXED`] に時刻を 100 ナノ秒の単位で足した壁時計 (u64 の上限で止まる) @test(virtual_time_moves_only_with_work_and_sleeps)
    #[must_use]
    pub const fn wall(self) -> WallClock {
        WallClock::FIXED.at_virtual_time(self.0)
    }

    /// `at` まで眠った後の時刻。
    ///
    /// # 契約
    /// - 後: 今と `at` の遅い方 @kani(host_virtual_time_never_goes_back)
    #[must_use]
    pub fn slept(self, at: Instant) -> VirtualTime {
        VirtualTime(self.0.max(at))
    }

    /// 仕事 `work` をした後の時刻。
    ///
    /// # 契約
    /// - 後: 命令一つにつき [`STEP`]、画素一つにつき [`PIXEL`] 進む。表せない時刻になるなら進まない @kani(host_virtual_time_never_goes_back) @test(virtual_time_moves_only_with_work_and_sleeps)
    #[must_use]
    pub fn worked(self, work: Work) -> VirtualTime {
        let spent = STEP.nanos().saturating_mul(work.steps).saturating_add(PIXEL.nanos().saturating_mul(work.pixels));
        VirtualTime(self.0.checked_add(Duration::from_nanos(spent)).absent(Absent::OutOfRange, self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Uncounted;
    use super::*;

    #[test]
    fn drawn_pixels_are_reported_once() {
        let mut drawn = Uncounted::default();
        drawn.drew(640 * 480);
        drawn.drew(8);
        assert_eq!(drawn.with(7), Work { steps: 7, pixels: 640 * 480 + 8 });
        assert_eq!(drawn.with(9), Work::steps(9));
        drawn.drew(u64::MAX);
        drawn.drew(1);
        assert_eq!(drawn.with(0).pixels, u64::MAX);
    }

    proptest::proptest! {
        /// 素朴な和と比べる。
        #[test]
        fn time_is_due_by_the_sum_of_all_work(pixels in 0u64..100_000, calls in 0u64..300, ran in 0u64..100_000) {
            let mut work = Uncounted::default();
            work.drew(pixels);
            for _ in 0..calls {
                work.called();
            }
            proptest::prop_assert_eq!(work.is_due(ran), u128::from(calls).strict_mul(384).strict_add(u128::from(ran)).strict_add(u128::from(pixels)) >= 65_536);
            work.timed();
            proptest::prop_assert_eq!(work.is_due(ran), ran >= 65_536);
            proptest::prop_assert_eq!(work.with(1).pixels, pixels);
        }
    }

    #[test]
    fn virtual_time_moves_only_with_work_and_sleeps() {
        let time = VirtualTime::ZERO.worked(Work::steps(1_500));
        assert_eq!(time.now().nanos(), 15_000);
        // 1024x768 の絵の写し一回は 0.8 ミリ秒ほど。
        let drawn = time.worked(Work { steps: 0, pixels: 1024 * 768 });
        assert_eq!(drawn.now().nanos(), 15_000 + 786_432);
        assert_eq!(drawn.slept(Instant::from_nanos(5)), drawn);
        let slept = drawn.slept(Instant::from_nanos(10_000_000_000));
        assert_eq!(slept.wall(), WallClock { utc: WallClock::FIXED.utc + 100_000_000, bias: WallClock::FIXED.bias });
        assert_eq!(slept.worked(Work::steps(u64::MAX)), slept);
    }
}
