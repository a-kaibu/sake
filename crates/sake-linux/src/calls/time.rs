//! 時刻を読むシステムコール。時刻はホストの時計のもの。

use sake::host::{Clock, Console, Control, WallClock};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;

use crate::calls::Service;
use crate::disk::stamp;
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// 1 秒のナノ秒。
pub(super) const SECOND: u64 = 1_000_000_000;

/// 時刻の欄の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// 秒とナノ秒が 32 ビットずつ (old_timespec32)。
    Narrow,
    /// 秒とナノ秒が 64 ビットずつ (__kernel_timespec)。
    Wide,
}

/// 秒と、その中のナノ秒。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Moment {
    pub(super) seconds: u64,
    pub(super) nanos: u64,
}

/// ゲストの渡す、秒とナノ秒 (かマイクロ秒) の組。
pub(super) type Pair = (i64, u32);

/// 32 ビットずつの組。
///
/// # 契約
/// - 後: 小さい端からの、符号つきの秒と、残り
///
/// 篩型で絞らない: 並びはどれでも (ゲストが決める)
#[flux_rs::spec(fn([u8; 8]) -> Pair)]
pub(super) fn narrow_pair([a, b, c, d, e, f, g, h]: [u8; 8]) -> Pair {
    (i64::from(i32::from_le_bytes([a, b, c, d])), u32::from_le_bytes([e, f, g, h]))
}

/// 64 ビットずつの組。32 ビットのプロセスのナノ秒の、上の半分は見ない。
///
/// # 契約
/// - 後: 小さい端からの、符号つきの秒と、残りの下の 32 ビット
///
/// 篩型で絞らない: 並びはどれでも (ゲストが決める)
#[flux_rs::spec(fn([u8; 16]) -> Pair)]
pub(super) const fn wide_pair([a, b, c, d, e, f, g, h, i, j, k, l, _, _, _, _]: [u8; 16]) -> Pair {
    (i64::from_le_bytes([a, b, c, d, e, f, g, h]), u32::from_le_bytes([i, j, k, l]))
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
pub(super) fn since_1970(wall: WallClock) -> Moment {
    let now = stamp(wall);
    Moment { seconds: now.seconds.cast_unsigned(), nanos: u64::from(now.nanos) }
}

/// 32 ビットの欄を二つ並べる。
///
/// # 契約
/// - 後: `first`、`second` の順の小さい端からの並び
///
/// 篩型で絞らない: 値はどれでも (並べるだけ)
#[flux_rs::spec(fn(u32, u32) -> [u8; 8])]
const fn pair(first: u32, second: u32) -> [u8; 8] {
    let [a, b, c, d] = first.to_le_bytes();
    let [e, f, g, h] = second.to_le_bytes();
    [a, b, c, d, e, f, g, h]
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// clock_gettime(2)。
    ///
    /// # 契約
    /// - 拒む: 無い時計なら EINVAL、書けない番地なら EFAULT。使った CPU の時間と、記述子の指す時計は扱わない使い方
    /// - 後: `at` に、時計 `clock` の今の時刻 @test(runtime_calls_match_linux)
    /// - 変える: self.host, self.memory
    /// - 失敗: 変えうる self.host, self.memory — 時刻を読んだ後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Shape) -> Result<u32, Failure>)]
    pub(super) fn clock(&mut self, clock: u32, at: u32, shape: Shape) -> Result<u32, Failure> {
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
        let done = match shape {
            Shape::Narrow => self.memory.copy_out(at, &pair(low32(now.seconds), low32(now.nanos)))? == 8,
            Shape::Wide => self.memory.copy_out(at, &[now.seconds.to_le_bytes(), now.nanos.to_le_bytes()].concat())? == 16,
        };
        if done { Ok(0) } else { Err(Errno::BadAddress.into()) }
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
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, Failure>)]
    pub(super) fn seconds(&mut self, at: u32) -> Result<u32, Failure> {
        let seconds = low32(since_1970(self.host.wall()).seconds);
        self.give(at, &seconds.to_le_bytes())?;
        Ok(seconds)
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
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u32, Failure>)]
    pub(super) fn time_of_day(&mut self, at: u32, zone: u32) -> Result<u32, Failure> {
        let now = since_1970(self.host.wall());
        let micros = u32::try_from(now.nanos / 1000).map_err(|_| state("1 秒を超えるマイクロ秒"))?;
        self.give(at, &pair(low32(now.seconds), micros))?;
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
