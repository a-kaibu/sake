//! ゲストの渡す時刻と待ち時間の判断と換算。

use crate::errno::Errno;

/// 1 秒のナノ秒。
pub const SECOND: u64 = 1_000_000_000;
/// 今の時刻にする、ナノ秒の値 (UTIME_NOW)。
pub const NOW: u64 = 0x3FFF_FFFF;
/// 変えない、ナノ秒の値 (UTIME_OMIT)。
pub const OMIT: u64 = 0x3FFF_FFFE;

/// 秒と、その中のナノ秒。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// 秒。
    pub seconds: u64,
    /// 1 秒に満たないナノ秒。
    pub nanos: u64,
}

/// 始まりからのナノ秒の数の時刻。
///
/// # 契約
/// - 後: 秒と、1 秒に満たないナノ秒 @test(sake-linux-core time::tests::moments_split_at_the_second)
///
/// 篩型で絞らない: 時刻はどの値でも (割るだけ)
#[must_use]
pub const fn moment(nanos: u64) -> Moment {
    Moment { seconds: nanos / SECOND, nanos: nanos % SECOND }
}

/// ゲストの渡した秒とナノ秒を、待ち時間として確かめる。
///
/// # 契約
/// - 拒む: 秒が負か、ナノ秒が 1 秒以上 (負の数を符号なしで読んだものも) なら EINVAL
/// - 後: 秒とナノ秒 @test(sake-linux-core time::tests::waits_are_checked)
///
/// # Errors
///
/// 正しくない時間なら [`Errno::Invalid`]。
pub fn wait((seconds, nanos): (i64, u64)) -> Result<(u64, u64), Errno> {
    let seconds = u64::try_from(seconds).map_err(|_| Errno::Invalid)?;
    if nanos < SECOND { Ok((seconds, nanos)) } else { Err(Errno::Invalid) }
}

/// [`wait`] で確かめた時間の、ナノ秒の数。
///
/// # 契約
/// - 後: ナノ秒の数。64 ビットを超えれば最大の値 @test(sake-linux-core time::tests::waits_are_checked)
///
/// # Errors
///
/// 正しくない時間なら [`Errno::Invalid`]。
pub fn span(pair: (i64, u64)) -> Result<u64, Errno> {
    let (seconds, nanos) = wait(pair)?;
    Ok(seconds.saturating_mul(SECOND).saturating_add(nanos))
}

/// ファイルの時刻を変える頼み一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touched {
    /// 今の時刻にする。
    Now,
    /// 変えない。
    Keep,
    /// その時刻にする。秒は負にもなる。
    At {
        /// 1970 年からの秒。
        seconds: i64,
        /// 1 秒に満たないナノ秒。
        nanos: u32,
    },
}

/// `utimensat` の秒とナノ秒の組の一つの頼み。
///
/// # 契約
/// - 拒む: ナノ秒が 1 秒以上で、今でも変えないでもなければ EINVAL
/// - 後: 今の時刻か、変えないか、その時刻 @test(touching_matches_linux) @test(sake-linux-core time::tests::touches_are_told_apart)
///
/// # Errors
///
/// 正しくないナノ秒なら [`Errno::Invalid`]。
pub fn touched((seconds, nanos): (i64, u64)) -> Result<Touched, Errno> {
    match nanos {
        NOW => Ok(Touched::Now),
        OMIT => Ok(Touched::Keep),
        _ if nanos < SECOND => u32::try_from(nanos).map(|nanos| Touched::At { seconds, nanos }).map_err(|_| Errno::Invalid),
        _ => Err(Errno::Invalid),
    }
}

#[cfg(test)]
mod tests;
