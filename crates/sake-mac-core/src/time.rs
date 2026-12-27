//! `time` と `gettimeofday` の時刻。

/// 一秒の、100 ナノ秒の数。
const PER_SECOND: u64 = 10_000_000;

/// 1970 年の始まりからの時刻 (`struct timeval`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// 秒。
    pub seconds: u64,
    /// 残りのマイクロ秒。
    pub microseconds: u32,
}

/// 1970 年の始まりからの 100 ナノ秒の数 `ticks` の時刻。
///
/// # 契約
/// - 後: 秒とマイクロ秒を合わせると、`ticks` を 1 マイクロ秒の下で切り捨てた値 @test(a_moment_is_the_ticks_cut_to_microseconds)
#[must_use]
pub const fn moment(ticks: u64) -> Moment {
    let [a, b, c, d, ..] = (ticks % PER_SECOND / 10).to_le_bytes();
    Moment { seconds: ticks / PER_SECOND, microseconds: u32::from_le_bytes([a, b, c, d]) }
}

#[cfg(test)]
mod tests;
