//! 時刻を読むシステムコール。時刻はホストの時計のもの。

use sake::guest::le_bytes;
use sake::host::{Clock, Console, Control, WallClock};
use sake_cpu::alu::low32;
use sake_guestmem::region::Region;

use crate::calls::Service;
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// 1 秒のナノ秒。
const SECOND: u64 = 1_000_000_000;

/// 時刻の欄の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// 秒とナノ秒が `long` ずつ (old_timespec32。Arm64 では __kernel_timespec と同じ)。
    Long,
    /// 秒とナノ秒が 64 ビットずつ (__kernel_timespec)。
    Wide,
}

/// 秒と、その中のナノ秒。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Moment {
    seconds: u64,
    nanos: u64,
}

/// 始まりからのナノ秒の数の時刻。
///
/// # 契約
/// - 後: 秒と、1 秒に満たないナノ秒 @test(sake-linux calls::time::tests::moments_split_at_the_second)
///
/// 篩型で絞らない: 時刻はどの値でも (割るだけ)
#[flux_rs::spec(fn(u64) -> Moment)]
const fn moment(nanos: u64) -> Moment {
    Moment { seconds: nanos / SECOND, nanos: nanos % SECOND }
}

/// 壁時計の、1970 年からの時刻。
///
/// # 契約
/// - 後: 1970 年 1 月 1 日 0 時 (UTC) からの秒とナノ秒。それより前なら 0 @test(sake-linux calls::time::tests::the_wall_clock_counts_from_1970)
const fn since_1970(wall: WallClock) -> Moment {
    let ticks = wall.utc.saturating_sub(WallClock::EPOCH_1970);
    Moment { seconds: ticks / 10_000_000, nanos: (ticks % 10_000_000).wrapping_mul(100) }
}

impl<R: Region, H: Clock + Console + Control, I: Input> Service<'_, R, H, I> {
    /// clock_gettime(2)。
    ///
    /// # 契約
    /// - 拒む: 無い時計なら EINVAL、書けない番地なら EFAULT。使った CPU の時間と、記述子の指す時計は扱わない使い方
    /// - 後: `at` に、時計 `clock` の今の時刻 @test(runtime_calls_match_linux)
    /// - 変える: self.host, self.memory
    /// - 失敗: 変えうる self.host, self.memory — 時刻を読んだ後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u64, Shape) -> Result<u64, Failure>)]
    pub(super) fn clock(&mut self, clock: u32, at: u64, shape: Shape) -> Result<u64, Failure> {
        let now = match clock {
            // CLOCK_REALTIME とその粗いもの、うるう秒の無いもの (ずれを知らされていなければ同じ)。
            0 | 5 | 11 => since_1970(self.host.wall()),
            // CLOCK_MONOTONIC と、その調整の無いもの・粗いもの、止まっている間も進むもの。
            1 | 4 | 6 | 7 => moment(self.host.now().nanos()),
            // 使った CPU の時間と、最上位のビットの立つ、他のプロセスか記述子の時計。
            2 | 3 | 0x8000_0000.. => return Err(Failure::Unsupported(Case::OtherClock)),
            // 目覚ましの付く時計 (8・9) は、電池で動く時計のある機械だけにある。
            _ => return Err(Errno::Invalid.into()),
        };
        let words = [now.seconds, now.nanos];
        let bytes = match shape {
            Shape::Long => self.abi.encode(&words),
            Shape::Wide => le_bytes(&words),
        };
        if self.memory.copy_out(at, &bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// time(2)。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: 1970 年からの秒の数。`at` があればそこにも書く @test(runtime_calls_match_linux)
    /// - 変える: self.host, self.memory
    /// - 失敗: 変えうる self.host, self.memory — 時刻を読んだ後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<u64, Failure>)]
    pub(super) fn seconds(&mut self, at: u64) -> Result<u64, Failure> {
        let seconds = low32(since_1970(self.host.wall()).seconds);
        self.give(at, &seconds.to_le_bytes())?;
        Ok(seconds.into())
    }

    /// gettimeofday(2)。カーネルの持つ地域のずれは、誰も入れていないので 0。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: `at` があれば 1970 年からの秒とマイクロ秒、`zone` があれば 0 を二つ @test(runtime_calls_match_linux)
    /// - 変える: self.host, self.memory
    /// - 失敗: 変えうる self.host, self.memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<u64, Failure>)]
    pub(super) fn time_of_day(&mut self, at: u64, zone: u64) -> Result<u64, Failure> {
        let now = since_1970(self.host.wall());
        self.give(at, &self.abi.encode(&[now.seconds, now.nanos / 1000]))?;
        self.give(zone, &[0; 8])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_split_at_the_second() {
        assert_eq!([0, SECOND - 1, SECOND, 5 * SECOND + 7].map(moment).map(|at| (at.seconds, at.nanos)), [(0, 0), (0, SECOND - 1), (1, 0), (5, 7)]);
    }

    #[test]
    fn the_wall_clock_counts_from_1970() {
        let at = |utc| since_1970(WallClock { utc, bias: -540 });
        assert_eq!(at(WallClock::EPOCH_1970 + 10_000_003), Moment { seconds: 1, nanos: 300 });
        assert_eq!(at(5), Moment { seconds: 0, nanos: 0 });
        assert_eq!(since_1970(WallClock::FIXED), Moment { seconds: 1_767_225_600, nanos: 0 });
    }
}
