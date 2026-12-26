//! FILETIME と DOS の日時 (FAT の 16 ビットの日付と時刻)、暦の欄の時刻の変換。
//!
//! DOS の日付は (年 - 1980) << 9 | 月 << 5 | 日、時刻は 時 << 11 | 分 << 5 | 秒 / 2。地方時と UTC の変換はしない
//! (どちらも渡された値をそのまま暦にする)。FILETIME から DOS へは次の 2 秒の境目へ切り上げてから変える
//! (guest/dostime.golden の to.odd・to.fraction・to.before)。

use sake_variant::calendar::{DAY_SECONDS, Month, civil, month_length};

/// FILETIME の 1 秒。
pub const SECOND: u64 = 10_000_000;
/// SYSTEMTIME の最初の年と最後の年。
pub const SYSTEM_YEARS: core::ops::RangeInclusive<u64> = 1601..=30827;
/// DOS の日付の最初の年。
pub const FIRST_YEAR: u64 = 1980;
/// DOS の日付の最後の年 (年の欄は 7 ビット)。
pub const LAST_YEAR: u64 = 2107;
/// DOS の時刻の粒度 (2 秒) の FILETIME の刻み。
const STEP: u64 = SECOND * 2;

/// FILETIME の DOS の日付と時刻。
///
/// # 契約
/// - 拒む: 切り上げた時刻が 1980 年から 2107 年の外なら None
/// - 後: 次の 2 秒の境目へ切り上げた時刻の (日付、時刻)
///
/// 篩型で絞らない: 時刻はどの値でも (分解するだけ)
#[must_use]
pub fn to_dos(ticks: u64) -> Option<(u16, u16)> {
    let steps = ticks.div_ceil(STEP);
    let seconds = steps.checked_mul(2)?;
    let (days, of_day) = (seconds / DAY_SECONDS, seconds % DAY_SECONDS);
    let (year, month, day) = civil(days);
    if !(FIRST_YEAR..=LAST_YEAR).contains(&year) {
        return None;
    }
    let date = (year.saturating_sub(FIRST_YEAR) << 9) | (month << 5) | day;
    let time = ((of_day / 3600) << 11) | ((of_day / 60 % 60) << 5) | (of_day % 60 / 2);
    Some((u16::try_from(date).ok()?, u16::try_from(time).ok()?))
}

/// DOS の日付と時刻の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DosTime {
    /// 年・月・日の語。
    pub date: u32,
    /// 時・分・秒の語。
    pub time: u32,
}

/// 暦の日付。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    /// 年。
    pub year: u64,
    /// 月 (1 から)。
    pub month: u64,
    /// 日 (1 から)。
    pub day: u64,
}

/// 一日の中の時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// 時。
    pub hour: u64,
    /// 分。
    pub minute: u64,
    /// 秒。
    pub second: u64,
}

/// DOS の日付と時刻の FILETIME。
///
/// # 契約
/// - 拒む: 月・日・時・分・秒のどれかが誤りなら None
/// - 後: 1601 年からの 100 ナノ秒
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[must_use]
pub fn from_dos(DosTime { date, time }: DosTime) -> Option<u64> {
    let year = FIRST_YEAR.saturating_add(u64::from(date >> 9));
    let (month, day) = (u64::from((date >> 5) & 0xF), u64::from(date & 0x1F));
    let (hour, minute, second) = (u64::from(time >> 11), u64::from((time >> 5) & 0x3F), u64::from(time & 0x1F).saturating_mul(2));
    if day == 0 || day > month_length(Month { year, month }) || hour >= 24 || minute >= 60 || second >= 60 {
        return None;
    }
    Some(ticks_at(Date { year, month, day }, Clock { hour, minute, second }))
}

/// 正しい暦の日付と時刻の、1601 年からの 100 ナノ秒。
///
/// # 契約
/// - 前: 年は 1601 以上で、日付と時刻は正しい @caller
/// - 後: 1601 年 1 月 1 日 0 時からの 100 ナノ秒
///
/// 篩型で絞らない: 欄は暦の値で、正しさは呼び出し元が確かめる
#[must_use]
pub fn ticks_at(Date { year, month, day }: Date, Clock { hour, minute, second }: Clock) -> u64 {
    let days = days_before(Month { year, month }).saturating_add(day.saturating_sub(1));
    let seconds = days.saturating_mul(DAY_SECONDS).saturating_add(hour.saturating_mul(3600)).saturating_add(minute.saturating_mul(60)).saturating_add(second);
    seconds.saturating_mul(SECOND)
}

/// SYSTEMTIME の欄 (年・月・曜日・日・時・分・秒・ミリ秒) の FILETIME。
///
/// # 契約
/// - 拒む: [`time_fields`] が None なら None
/// - 後: 1601 年からの 100 ナノ秒
///
/// 篩型で絞らない: 欄はゲストの値で、u64 の全ての値をとる (誤りは None)
#[must_use]
pub fn from_fields(fields: &[u64]) -> Option<u64> {
    let TimeFields { date, time, milliseconds } = time_fields(fields)?;
    Some(ticks_at(date, time).saturating_add(milliseconds.saturating_mul(SECOND / 1000)))
}

/// 確かめた SYSTEMTIME の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeFields {
    /// 年・月・日。
    pub date: Date,
    /// 時・分・秒。
    pub time: Clock,
    /// ミリ秒。
    pub milliseconds: u64,
}

/// SYSTEMTIME の欄を確かめる (曜日は見ない)。
///
/// # 契約
/// - 拒む: 欄が 8 つでないか、年が 1601..=30827 の外、日がその月に無い、時・分・秒・ミリ秒が範囲の外なら None
/// - 後: 曜日を除いた欄 @kani(system_time_fields)
///
/// 篩型で絞らない: 欄はゲストの値で、u64 の全ての値をとる (誤りは None)
#[must_use]
pub fn time_fields(fields: &[u64]) -> Option<TimeFields> {
    let &[year, month, _weekday, day, hour, minute, second, milliseconds] = fields else { return None };
    if !SYSTEM_YEARS.contains(&year) || day == 0 || day > month_length(Month { year, month }) || hour >= 24 || minute >= 60 || second >= 60 || milliseconds >= 1000 {
        return None;
    }
    Some(TimeFields { date: Date { year, month, day }, time: Clock { hour, minute, second }, milliseconds })
}

/// 1601 年 1 月 1 日から、その年の月の 1 日までの日の数。
///
/// # 契約
/// - 前: 年は 1601 以上
/// - 後: 日の数
///
/// 篩型で絞らない: 年月はどの値でも (日数を数えるだけ)
#[must_use]
pub fn days_before(Month { year, month }: Month) -> u64 {
    let years = year.saturating_sub(1601);
    let mut days = years.saturating_mul(365).saturating_add(years / 4).saturating_sub(years / 100).saturating_add(years / 400);
    let mut earlier = 1u64;
    while earlier < month {
        days = days.saturating_add(month_length(Month { year, month: earlier }));
        earlier = earlier.saturating_add(1);
    }
    days
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
