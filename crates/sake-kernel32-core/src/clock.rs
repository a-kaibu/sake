//! FILETIME と SYSTEMTIME の計算。暦はグレゴリオ暦を 1601 年から先へ延ばしたもの (guest/clock.golden)。

pub mod calls;

use sake_num::Clamped;
use sake_variant::calendar::{DAY_SECONDS, civil};

/// FILETIME の 1 秒。
pub const SECOND: u64 = 10_000_000;

/// FILETIME の 1 分。
const MINUTE: i64 = 600_000_000;

/// `FileTimeToSystemTime` が変えられる最大の FILETIME (符号つきの 64 ビットの最大)。
pub const LARGEST: u64 = 0x7FFF_FFFF_FFFF_FFFF;

/// 1601 年からの 100 ナノ秒 `ticks` の FILETIME。
///
/// # 契約
/// - 後: dwLowDateTime、dwHighDateTime の順の 8 バイト @kani(file_time_is_low_then_high)
#[must_use]
pub const fn file_time(ticks: u64) -> [u8; 8] {
    ticks.to_le_bytes()
}

/// 比べる二つの FILETIME。
#[derive(Clone, Copy, Debug)]
pub struct Times {
    /// 一つ目。
    pub first: u64,
    /// 二つ目。
    pub second: u64,
}

/// CompareFileTime の答え (LONG の -1・0・1 を 32 ビットで)。
///
/// # 契約
/// - 後: `first < second` なら 0xFFFF_FFFF、等しければ 0、大きければ 1 @test(sake::guests fileattr::the_default_host_matches_windows)
#[must_use]
pub fn order_of(Times { first, second }: Times) -> u32 {
    match first.cmp(&second) {
        core::cmp::Ordering::Less => u32::MAX,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}

/// 地方時の FILETIME に、ずれ (UTC - 地方時、分) を足す ([`to_local`] の逆)。
///
/// # 契約
/// - 後: `local` + `bias` 分 (64 ビットで回る) @test(sake::guests fileattr::the_default_host_matches_windows)
#[must_use]
pub fn to_utc(local: u64, bias: i32) -> u64 {
    local.wrapping_add(i64::from(bias).wrapping_mul(MINUTE).cast_unsigned())
}

/// UTC の FILETIME から、ずれ (UTC - 地方時、分) を引く。
///
/// # 契約
/// - 後: `utc` - `bias` 分 (64 ビットで回る) @test(sake::guests clock::the_default_host_matches_windows)
#[must_use]
pub fn to_local(utc: u64, bias: i32) -> u64 {
    utc.wrapping_sub(i64::from(bias).wrapping_mul(MINUTE).cast_unsigned())
}

/// 壁時計の今 (`utc`、100 ナノ秒の数) とずれ `bias` の地方時の今日 (年、月 (1 から)、日 (1 から))。
///
/// # 契約
/// - 後: ずれを引いた日 @test(a_day_is_the_civil_date_of_its_seconds)
#[must_use]
pub fn today(utc: u64, bias: i32) -> (u64, u64, u64) {
    civil(to_local(utc, bias) / SECOND / DAY_SECONDS)
}

/// 16 ビットの欄 (年は 30828 まで、他は小さい) を詰める。
///
/// # 契約
/// - 後: `value` (16 ビットを超えれば 0xFFFF) のリトルエンディアンの 2 バイト @test(sake::guests clock::the_default_host_matches_windows)
fn field(value: u64) -> [u8; 2] {
    u16::clamped(value).to_le_bytes()
}

/// FILETIME の SYSTEMTIME の 16 バイト。
///
/// # 契約
/// - 後: 年・月・曜日 (日曜が 0)・日・時・分・秒・ミリ秒の 16 ビットの欄 @test(sake::guests clock::the_default_host_matches_windows)
#[must_use]
pub fn calendar(ticks: u64) -> [u8; 16] {
    let (seconds, fraction) = (ticks / SECOND, ticks % SECOND);
    let (days, of_day) = (seconds / DAY_SECONDS, seconds % DAY_SECONDS);
    let (year, month, day) = civil(days);
    // 1601 年 1 月 1 日は月曜日。
    let weekday = days.saturating_add(1) % 7;
    let parts = [year, month, weekday, day, of_day / 3600, of_day / 60 % 60, of_day % 60, fraction / 10_000];
    let mut bytes = [0u8; 16];
    for (slot, value) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(parts) {
        *slot = field(value);
    }
    bytes
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
