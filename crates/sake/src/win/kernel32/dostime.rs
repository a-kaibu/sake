//! FILETIME と DOS の日時 (FAT の 16 ビットの日付と時刻) の変換 (kernel32 の `FileTimeToDosDateTime`・
//! `DosDateTimeToFileTime`) と、暦の時刻 (SYSTEMTIME) から FILETIME への変換 (`SystemTimeToFileTime`)。
//!
//! DOS の日付は (年 - 1980) << 9 | 月 << 5 | 日、時刻は 時 << 11 | 分 << 5 | 秒 / 2。地方時と UTC の変換はしない
//! (どちらも渡された値をそのまま暦にする)。FILETIME から DOS へは次の 2 秒の境目へ切り上げてから変える
//! (guest/dostime.golden の to.odd・to.fraction・to.before)。

use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::kernel32::clock::{DAY_SECONDS, SECOND, civil, month_length};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// DOS の日時の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "FileTimeToDosDateTime", file_time_to_dos_date_time),
    api!(Kernel32, "DosDateTimeToFileTime", dos_date_time_to_file_time),
    api!(Kernel32, "SystemTimeToFileTime", system_time_to_file_time),
];

/// SYSTEMTIME の最初の年と最後の年。
const SYSTEM_YEARS: core::ops::RangeInclusive<u64> = 1601..=30827;

/// DOS の日付の最初の年。
const FIRST_YEAR: u64 = 1980;
/// DOS の日付の最後の年 (年の欄は 7 ビット)。
const LAST_YEAR: u64 = 2107;
/// DOS の時刻の粒度 (2 秒) の FILETIME の刻み。
const STEP: u64 = SECOND * 2;

/// FILETIME を DOS の日付と時刻にする。
///
/// # 契約
/// - 拒む: ゲストのメモリを読み書きできなければアクセス違反の返事
/// - 後: 次の 2 秒の境目へ切り上げた時刻が 1980 年から 2107 年なら日付と時刻を書いて TRUE (最後のエラーは変えない)、外なら出力に触れず ERROR_INVALID_PARAMETER で FALSE @test(sake::guests dostime::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn file_time_to_dos_date_time(ctx: &mut Ctx<'_, '_, Kernel32>, (input, date, time): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    let ticks = match abi::read_value::<[u8; 8]>(ctx.process(), ctx.env(), Va::new(input)).or_raise(at)? {
        Ok(bytes) => u64::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let Some((dos_date, dos_time)) = to_dos(ticks) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    if let Err(reply) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(date), &dos_date.to_le_bytes()).or_raise(at)? {
        return Ok(reply);
    }
    Ok(abi::write_bytes(ctx.process(), ctx.env(), Va::new(time), &dos_time.to_le_bytes()).or_raise(at)?.err().unwrap_or(Reply::Return(TRUE)))
}

/// FILETIME の DOS の日付と時刻。
///
/// # 契約
/// - 拒む: 切り上げた時刻が 1980 年から 2107 年の外なら None
/// - 後: 次の 2 秒の境目へ切り上げた時刻の (日付、時刻) @test(sake::guests dostime::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (分解するだけ)
#[flux_rs::spec(fn(u64) -> Option<(u16, u16)>)]
fn to_dos(ticks: u64) -> Option<(u16, u16)> {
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

/// DOS の日付と時刻を FILETIME にする。
///
/// # 契約
/// - 拒む: ゲストのメモリへ書けなければアクセス違反の返事
/// - 後: 月・日 (その月の長さまで)・時・分・秒が正しければ FILETIME を書いて TRUE (最後のエラーは変えない)、誤りなら出力に触れず ERROR_INVALID_PARAMETER で FALSE @test(sake::guests dostime::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn dos_date_time_to_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, (date, time, out): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    let Some(ticks) = from_dos(date & 0xFFFF, time & 0xFFFF) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    Ok(abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &ticks.to_le_bytes()).or_raise(at)?.err().unwrap_or(Reply::Return(TRUE)))
}

/// DOS の日付と時刻の FILETIME。
///
/// # 契約
/// - 拒む: 月・日・時・分・秒のどれかが誤りなら None
/// - 後: 1601 年からの 100 ナノ秒 @test(sake::guests dostime::the_default_host_matches_windows)
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32, u32) -> Option<u64>)]
fn from_dos(date: u32, time: u32) -> Option<u64> {
    let year = FIRST_YEAR.saturating_add(u64::from(date >> 9));
    let (month, day) = (u64::from((date >> 5) & 0xF), u64::from(date & 0x1F));
    let (hour, minute, second) = (u64::from(time >> 11), u64::from((time >> 5) & 0x3F), u64::from(time & 0x1F).saturating_mul(2));
    if day == 0 || day > month_length(year, month) || hour >= 24 || minute >= 60 || second >= 60 {
        return None;
    }
    Some(ticks_at((year, month, day), (hour, minute, second)))
}

/// 正しい暦の日付と時刻の、1601 年からの 100 ナノ秒。
///
/// # 契約
/// - 前: 年は 1601 以上で、日付と時刻は正しい @caller
/// - 後: 1601 年 1 月 1 日 0 時からの 100 ナノ秒 @test(sake::guests dostime::the_default_host_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄は暦の値で、正しさは呼び出し元が確かめる
#[flux_rs::sig(fn((u64, u64, u64), (u64, u64, u64)) -> u64)]
fn ticks_at((year, month, day): (u64, u64, u64), (hour, minute, second): (u64, u64, u64)) -> u64 {
    let days = days_before(year, month).saturating_add(day.saturating_sub(1));
    let seconds = days.saturating_mul(DAY_SECONDS).saturating_add(hour.saturating_mul(3600)).saturating_add(minute.saturating_mul(60)).saturating_add(second);
    seconds.saturating_mul(SECOND)
}

/// 暦の時刻 (SYSTEMTIME) を FILETIME にする。曜日の欄は使わない。
///
/// # 契約
/// - 拒む: ゲストのメモリを読み書きできなければアクセス違反の返事
/// - 後: 年 (1601 から 30827)・月・日 (その月の長さまで)・時・分・秒・ミリ秒が正しければ FILETIME を書いて TRUE (最後のエラーは変えない)、誤りなら出力に触れず ERROR_INVALID_PARAMETER で FALSE @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn system_time_to_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, (input, out): (Va, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    let fields = match abi::read_value::<[u8; 16]>(ctx.process(), ctx.env(), input).or_raise(at)? {
        Ok(bytes) => bytes.as_chunks::<2>().0.iter().map(|pair| u64::from(u16::from_le_bytes(*pair))).collect::<Vec<u64>>(),
        Err(reply) => return Ok(reply),
    };
    let Some(ticks) = from_fields(&fields) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    Ok(abi::write_bytes(ctx.process(), ctx.env(), out, &ticks.to_le_bytes()).or_raise(at)?.err().unwrap_or(Reply::Return(TRUE)))
}

/// SYSTEMTIME の欄 (年・月・曜日・日・時・分・秒・ミリ秒) の FILETIME。
///
/// # 契約
/// - 拒む: [`time_fields`] が None なら None
/// - 後: 1601 年からの 100 ナノ秒 @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はゲストの値で、u64 の全ての値をとる (誤りは None)
#[flux_rs::sig(fn(&[u64]) -> Option<u64>)]
fn from_fields(fields: &[u64]) -> Option<u64> {
    let TimeFields { date, time, milliseconds } = time_fields(fields)?;
    Some(ticks_at(date, time).saturating_add(milliseconds.saturating_mul(SECOND / 1000)))
}

/// 確かめた SYSTEMTIME の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TimeFields {
    /// 年・月・日。
    date: (u64, u64, u64),
    /// 時・分・秒。
    time: (u64, u64, u64),
    /// ミリ秒。
    milliseconds: u64,
}

/// SYSTEMTIME の欄を確かめる (曜日は見ない)。
///
/// # 契約
/// - 拒む: 欄が 8 つでないか、年が 1601..=30827 の外、日がその月に無い、時・分・秒・ミリ秒が範囲の外なら None
/// - 後: 曜日を除いた欄 @kani(system_time_fields)
///
/// 篩型で絞らない: 欄はゲストの値で、u64 の全ての値をとる (誤りは None)
#[flux_rs::sig(fn(&[u64]) -> Option<TimeFields>)]
fn time_fields(fields: &[u64]) -> Option<TimeFields> {
    let &[year, month, _weekday, day, hour, minute, second, milliseconds] = fields else { return None };
    if !SYSTEM_YEARS.contains(&year) || day == 0 || day > month_length(year, month) || hour >= 24 || minute >= 60 || second >= 60 || milliseconds >= 1000 {
        return None;
    }
    Some(TimeFields { date: (year, month, day), time: (hour, minute, second), milliseconds })
}

/// 1601 年 1 月 1 日から、年 `year` の月 `month` の 1 日までの日の数。
///
/// # 契約
/// - 前: `year` >= 1601
/// - 後: 日の数 @test(sake::guests dostime::the_default_host_matches_windows)
///
/// 篩型で絞らない: 年月はどの値でも (日数を数えるだけ)
#[flux_rs::spec(fn(u64, u64) -> u64)]
fn days_before(year: u64, month: u64) -> u64 {
    let years = year.saturating_sub(1601);
    let mut days = years.saturating_mul(365).saturating_add(years / 4).saturating_sub(years / 100).saturating_add(years / 400);
    let mut earlier = 1u64;
    while earlier < month {
        days = days.saturating_add(month_length(year, earlier));
        earlier = earlier.saturating_add(1);
    }
    days
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::super::clock::leap;
    use super::{from_dos, to_dos};

    /// DOS へ変えて戻すと、2 秒の境目へ切り上げた時刻になる (1980 年から 2107 年の全ての年の 3 月 1 日)。
    #[test]
    fn the_round_trip_lands_on_the_next_even_second() {
        for year in 1980u32..=2107 {
            let offset = year.saturating_sub(1980) << 9;
            let date = offset | (3 << 5) | 1;
            let ticks = from_dos(date, 0).unwrap_or_default();
            assert_eq!(to_dos(ticks.saturating_add(1)), Some((u16::try_from(date).unwrap_or_default(), 1)), "{year}");
            assert_eq!(leap(u64::from(year)), from_dos(offset | (2 << 5) | 0x1D, 0).is_some(), "{year}");
        }
    }
}
