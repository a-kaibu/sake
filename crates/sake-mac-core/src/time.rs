//! `time` と `gettimeofday` の時刻、`utimes` と `select` が受ける `struct timeval`。

use core::time::Duration;
use sake_num::Clamped;

/// 秒は符号付き 64 ビット、マイクロ秒は符号付き 32 ビット。最後の 4 バイトは詰め物。
pub(crate) const fn read_timeval(bytes: [u8; 16]) -> (i64, i32) {
    let [a, b, c, d, e, f, g, h, i, j, k, l, ..] = bytes;
    (i64::from_le_bytes([a, b, c, d, e, f, g, h]), i32::from_le_bytes([i, j, k, l]))
}

/// `utimes` の時刻を、ファイルの秒とナノ秒に直す。
///
/// # 契約
/// - 後: 負や 1 秒以上のマイクロ秒も秒と合わせ、合計だけを符号付き 64 ビットのナノ秒の範囲に収める @test(file_time_limits_apply_after_combining_both_fields) @test(file_times_and_waits_interpret_the_same_timeval_differently)
#[must_use]
pub fn file_time(bytes: [u8; 16]) -> (i64, u32) {
    let (seconds, micros) = read_timeval(bytes);
    let total = i128::from(seconds).saturating_mul(1_000_000).saturating_add(i128::from(micros));
    let nanos = i64::clamped(total.saturating_mul(1_000));
    (nanos.div_euclid(1_000_000_000), u32::clamped(nanos.rem_euclid(1_000_000_000)))
}

/// 1970 年の始まりからの時刻 (`struct timeval`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// 秒。
    pub seconds: u64,
    /// 残りのマイクロ秒。
    pub microseconds: u32,
}

impl Moment {
    /// Unix の時刻を `gettimeofday` の精度で表す。
    ///
    /// # 契約
    /// - 後: 秒はそのまま、端数はマイクロ秒未満を切り捨てた値 @test(timevals_keep_whole_microseconds)
    #[must_use]
    pub const fn from_unix_time(elapsed: Duration) -> Moment {
        Moment { seconds: elapsed.as_secs(), microseconds: elapsed.subsec_micros() }
    }
}

/// 1970 年の始まりからの 100 ナノ秒の数 `ticks` の時刻。
///
/// # 契約
/// - 後: 秒とマイクロ秒を合わせると、`ticks` を 1 マイクロ秒の下で切り捨てた値 @test(a_moment_is_the_ticks_cut_to_microseconds)
#[must_use]
pub const fn moment(ticks: u64) -> Moment {
    Moment::from_unix_time(Duration::from_micros(ticks / 10))
}

/// `struct timespec`。
#[derive(Clone, Copy, Debug)]
pub struct Timespec {
    /// 秒。
    pub seconds: i64,
    /// ナノ秒。
    pub nanoseconds: i64,
}

/// `nanosleep` の `timespec` の長さ (ナノ秒)。秒が負か、ナノ秒が 0 から 999,999,999 の外なら `None` (EINVAL)。
///
/// # 契約
/// - 後: 受ける値は秒とナノ秒の和 (あふれは最大) @test(a_sleep_lasts_its_seconds_and_nanoseconds)
#[must_use]
pub const fn asleep(Timespec { seconds, nanoseconds }: Timespec) -> Option<u64> {
    if seconds < 0 || nanoseconds < 0 || nanoseconds >= 1_000_000_000 {
        return None;
    }
    Some(seconds.cast_unsigned().saturating_mul(1_000_000_000).saturating_add(nanoseconds.cast_unsigned()))
}

#[cfg(test)]
mod tests;
