//! 壁時計、時刻の変換、起動からの時計。
//!
//! kernel32 の `GetSystemTimeAsFileTime`・`GetTimeZoneInformation`・`FileTimeToLocalFileTime`・`FileTimeToSystemTime`・`GetSystemTime`・
//! `GetLocalTime`・`GetTickCount64`・`QueryPerformanceFrequency`・`QueryPerformanceCounter`。
//!
//! 壁時計はホストが読む ([`crate::host::Clock::wall`])。地方時はホストが渡す UTC からのずれ一つで決め、
//! 夏時間の規則は持たない (`GetTimeZoneInformation` は TIME_ZONE_ID_UNKNOWN と、ずれだけの情報を返す)。
//! 暦の計算はグレゴリオ暦を 1601 年から先へ延ばしたもの (guest/clock.golden)。

use crate::win::Env;

pub use sake_kernel32_core::clock::{SECOND, file_time};
use sake_kernel32_core::clock::{calendar, to_local};

/// 壁時計の今の地方時の SYSTEMTIME の 8 語 (年・月・曜日・日・時・分・秒・ミリ秒)。
///
/// # 契約
/// - 後: [`local_now`] と同じ欄 @test(sake::win16 the_dos_clock_is_the_local_time)
/// - 変える: env
///
/// 篩型で絞らない: 整数を受け取らない
pub(in crate::win) fn local_words(env: &mut Env<'_>) -> [u16; 8] {
    let wall = env.host.wall();
    let bytes = calendar(to_local(wall.utc, wall.bias));
    let mut words = [0_u16; 8];
    for (word, pair) in words.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *word = u16::from_le_bytes(*pair);
    }
    words
}

