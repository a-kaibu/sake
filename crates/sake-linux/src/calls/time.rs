//! 時刻を読むシステムコール。時刻はホストの時計のもの。

use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::le_bytes;
use sake_core::host::{Clock, Console, Control, WallClock};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::time::{Moment, TICK, moment};
use sake_linux_core::timens;

mod adjust;
mod namespace;

use crate::abi::Abi;
use crate::calls::Service;
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// 時刻の欄の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 秒とナノ秒が `long` ずつ (old_timespec32。Arm64 では __kernel_timespec と同じ)。
    Long,
    /// 秒とナノ秒が 64 ビットずつ (__kernel_timespec)。
    Wide,
}

/// ゲストの渡す、秒と、ナノ秒 (かマイクロ秒) の組。
pub(super) type Pair = (i64, u64);

impl Shape {
    /// 実行ファイルの種類 `abi` での、組のバイト数。
    ///
    /// # 契約
    /// - 後: 二つの欄の長さの和 @test(sake-linux calls::time::tests::pairs_are_read_at_the_width_of_the_process)
    #[flux_rs::spec(fn(Self, Abi) -> usize{v: v == 8 || v == 16})]
    pub(super) const fn size(self, abi: Abi) -> usize {
        match self {
            Shape::Long => if abi.word() == 4 { 8 } else { 16 },
            Shape::Wide => 16,
        }
    }

    /// 組 `words` の並び。
    pub(super) fn encode(self, abi: Abi, words: &[u64; 2]) -> Vec<u8> {
        match self {
            Shape::Long => abi.encode(words),
            Shape::Wide => Abi::Arm64.encode(words),
        }
    }

    /// 並び `bytes` の組。
    ///
    /// # 契約
    /// - 後: 符号つきの秒と、残り。32 ビットのプロセスの残りの、上の半分は見ない。足りない欄は 0 @test(sake-linux calls::time::tests::pairs_are_read_at_the_width_of_the_process)
    pub(super) fn pair(self, abi: Abi, bytes: &[u8]) -> Pair {
        let words = match self {
            Shape::Long => abi.decode(bytes),
            Shape::Wide => Abi::Arm64.decode(bytes),
        };
        let mut words = words.into_iter();
        let (seconds, rest) = (words.next().absent(Absent::PastEnd, 0), words.next().absent(Absent::PastEnd, 0));
        match abi {
            Abi::I386 => (if self == Shape::Long { i64::from(low32(seconds).cast_signed()) } else { seconds.cast_signed() }, low32(rest).into()),
            Abi::Arm64 | Abi::X64 => (seconds.cast_signed(), rest),
        }
    }
}

/// 壁時計の、1970 年からの時刻。
///
/// # 契約
/// - 後: 1970 年 1 月 1 日 0 時 (UTC) からの秒とナノ秒。それより前なら 0 @test(sake-linux calls::time::tests::the_wall_clock_counts_from_1970)
pub(crate) fn since_1970(wall: WallClock) -> Moment {
    wall.since_unix_epoch().into()
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// clock_gettime(2)。
    ///
    /// # 契約
    /// - 拒む: 無い時計なら EINVAL、書けない番地なら EFAULT。他のプロセスや記述子の指す時計は扱わない使い方
    /// - 後: `at` に、時計 `clock` の今の時刻 @test(runtime_calls_match_linux)
    /// - 失敗: 変えうる self.host, self.memory — 時刻を読んだ後で断る
    #[flux_rs::spec(fn(&mut Self, u32, u64, Shape) -> Result<u64, Failure>)]
    pub(super) fn clock(&mut self, clock: u32, at: u64, shape: Shape) -> Result<u64, Failure> {
        let now = match clock {
            // CLOCK_REALTIME と、うるう秒の無いもの (ずれを知らされていなければ同じ)。
            0 | 11 => since_1970(self.host.wall()),
            // CLOCK_REALTIME_COARSE。
            5 => since_1970(self.host.wall()).coarse(),
            // CLOCK_MONOTONIC と、その調整の無いもの、止まっている間も進むもの。
            1 | 4 => moment(self.shifted_now(timens::Clock::Monotonic)),
            7 => moment(self.shifted_now(timens::Clock::Boottime)),
            // CLOCK_MONOTONIC_COARSE。
            6 => moment(self.shifted_now(timens::Clock::Monotonic)).coarse(),
            // CLOCK_PROCESS_CPUTIME_ID と CLOCK_THREAD_CPUTIME_ID は、getrusage と同じ帳簿の時間。
            2 => moment(self.process.account.own.time),
            3 => moment(self.thread.used.time),
            // 最上位のビットの立つ、他のプロセスか記述子の時計。
            0x8000_0000.. => return Err(Failure::Unsupported(Case::OtherClock)),
            // 目覚ましの付く時計 (8・9) は、電池で動く時計のある機械だけにある。
            _ => return Err(Errno::Invalid.into()),
        };
        self.give_time(at, shape, [now.seconds, now.nanos])
    }

    /// 秒とナノ秒の組を、形 `shape` で `at` に書く。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    #[flux_rs::spec(fn(&mut Self, u64, Shape, [u64; 2]) -> Result<u64, Failure>)]
    fn give_time(&mut self, at: u64, shape: Shape, words: [u64; 2]) -> Result<u64, Failure> {
        let bytes = match shape {
            Shape::Long => self.abi.encode(&words),
            Shape::Wide => le_bytes(&words),
        };
        if self.memory.copy_out(at, &bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// clock_getres(2)。粗い時計は一刻み、他の時計は 1 ナノ秒。
    ///
    /// # 契約
    /// - 拒む: 無い時計なら EINVAL、書けない番地なら EFAULT。記述子の指す時計は扱わない使い方
    /// - 後: `at` が 0 でなければ、時計 `clock` の刻み @test(runtime_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, u64, Shape) -> Result<u64, Failure>)]
    pub(super) fn clock_resolution(&mut self, clock: u32, at: u64, shape: Shape) -> Result<u64, Failure> {
        let nanos = match clock {
            // 壁時計、単調な時計、使った CPU の時間、うるう秒の無いもの。
            0..=4 | 7 | 11 => 1,
            // 粗い時計。
            5 | 6 => TICK,
            0x8000_0000.. => return Err(Failure::Unsupported(Case::OtherClock)),
            _ => return Err(Errno::Invalid.into()),
        };
        if at == 0 {
            return Ok(0);
        }
        self.give_time(at, shape, [0, nanos])
    }

    /// time(2)。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: 1970 年からの秒の数。`at` があればそこにも書く @test(runtime_calls_match_linux)
    /// - 失敗: 変えうる self.host, self.memory — 時刻を読んだ後で断る
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<u64, Failure>)]
    pub(super) fn seconds(&mut self, at: u64) -> Result<u64, Failure> {
        let seconds = since_1970(self.host.wall()).seconds;
        self.give(at, &self.abi.encode(&[seconds]))?;
        Ok(seconds)
    }

    /// gettimeofday(2)。カーネルの持つ地域のずれは、誰も入れていないので 0。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: `at` があれば 1970 年からの秒とマイクロ秒、`zone` があれば 0 を二つ @test(runtime_calls_match_linux)
    /// - 失敗: 変えうる self.host, self.memory — 前の部分を書いた後で断る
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
    fn pairs_are_read_at_the_width_of_the_process() {
        let bytes = [0xFF, 0xFF, 0xFF, 0xFF, 5, 0, 0, 0, 7, 0, 0, 0, 1, 0, 0, 0];
        let read = |shape: Shape, abi| (shape.size(abi), shape.pair(abi, &bytes));
        assert_eq!(read(Shape::Long, Abi::I386), (8, (-1, 5)));
        assert_eq!(read(Shape::Wide, Abi::I386), (16, (0x5_FFFF_FFFF, 7)));
        assert_eq!([Shape::Long, Shape::Wide].map(|shape| read(shape, Abi::Arm64)), [(16, (0x5_FFFF_FFFF, 0x1_0000_0007)); 2]);
    }

    #[test]
    fn the_wall_clock_counts_from_1970() {
        let at = |utc| since_1970(WallClock { utc, bias: -540 });
        assert_eq!(at(WallClock::EPOCH_1970 + 10_000_003), Moment { seconds: 1, nanos: 300 });
        assert_eq!(at(5), Moment { seconds: 0, nanos: 0 });
        assert_eq!(since_1970(WallClock::FIXED), Moment { seconds: 1_767_225_600, nanos: 0 });
    }
}
