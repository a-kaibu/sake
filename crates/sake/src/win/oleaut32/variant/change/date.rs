//! 日時の数 (1899 年 12 月 30 日からの日の数。負でも端数は時刻として足す) と、その文字列。
//!
//! 全て Windows 実機 (guest/vardate.golden・guest/varday.golden・guest/varjapan.golden) で測った。

use crate::win::cases::Oleaut32Case;
use crate::win::kernel32::clock::{DAY_SECONDS, civil, month_length};

use super::Refused;
use super::amount::DATE_ABOVE;
use super::locale::Locale;

mod shape;
mod text;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 暦の計算に使う年のずれ。400 の倍数なので曜日も閏年も同じで、西暦 100 年も 1601 年より後になる。
const SHIFT_YEARS: u64 = 2000;
/// ずらした暦で、1601 年 1 月 1 日から 1899 年 12 月 30 日までの日の数。
const EPOCH: i64 = 109_205 + 730_485;
/// 0001 年 1 月 1 日から 1601 年 1 月 1 日までの日の数。
const BEFORE_1601: u64 = 584_388;
/// 一番早い日 (西暦 100 年 1 月 1 日)。
const FIRST_DAY: i64 = -657_434;
/// 使える年。
const YEARS: core::ops::RangeInclusive<u64> = 100..=9999;
/// 1 日の秒の数。
const DAY: f64 = 86_400.0;

/// `year` 年 `month` 月 `day` 日の、日時の数の整数の部分。
///
/// # 契約
/// - 拒む: 100 年から 9999 年の暦に無い日なら `None` @kani(oleaut_date_days)
/// - 後: 1899 年 12 月 30 日からの日の数で、[`calendar`] の逆 @test(sake win::oleaut32::variant::change::date::tests::every_day_goes_and_comes_back)
///
/// 篩型で絞らない: 値はどの値でも (暦の範囲を確かめる)
#[flux_rs::spec(fn(u64, u64, u64) -> Option<i64>)]
fn day(year: u64, month: u64, day: u64) -> Option<i64> {
    if !YEARS.contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let year = year.saturating_add(SHIFT_YEARS);
    if day == 0 || day > month_length(year, month) {
        return None;
    }
    let past = year.saturating_sub(1);
    let leaps = (past / 4).saturating_sub(past / 100).saturating_add(past / 400);
    let mut days = past.saturating_mul(365).saturating_add(leaps).saturating_add(day.saturating_sub(1)).saturating_sub(BEFORE_1601);
    for before in 1..month {
        days = days.saturating_add(month_length(year, before));
    }
    days.checked_signed_diff(EPOCH.cast_unsigned())
}

/// 日時の数の整数の部分 `days` の (年, 月, 日)。
///
/// # 契約
/// - 拒む: 100 年から 9999 年の外なら `None`
/// - 後: [`day`] の逆 @test(sake win::oleaut32::variant::change::date::tests::every_day_goes_and_comes_back)
///
/// 篩型で絞らない: 日の数はどの値でも (範囲を確かめる)
#[flux_rs::spec(fn(i64) -> Option<(u64, u64, u64)>)]
fn calendar(days: i64) -> Option<(u64, u64, u64)> {
    if days < FIRST_DAY {
        return None;
    }
    let (year, month, day) = civil(u64::try_from(days.saturating_add(EPOCH)).ok()?);
    let year = year.checked_sub(SHIFT_YEARS)?;
    YEARS.contains(&year).then_some((year, month, day))
}

/// 日時の文字列 `units` の、日時の数。`today` は今年。
///
/// # 契約
/// - 拒む: [`text::items`] と [`shape::moment`] の拒むもの
/// - 後: 読んで組み立てた日と時刻 @test(sake::guests varday::the_default_host_matches_windows)
///
/// 篩型で絞らない: 年は暦の計算が範囲を確かめる
#[flux_rs::spec(fn(&[u16], Locale, u32) -> Result<f64, Refused>)]
pub(super) fn read(units: &[u16], locale: Locale, today: u32) -> Result<f64, Refused> {
    let moment = shape::moment(&text::items(units, locale)?, locale, today)?;
    let days = i32::try_from(moment.days).map_err(|_| Refused::Mismatch)?;
    Ok(serial(days, moment.seconds))
}

/// 日 `days` の 0 時から `seconds` 秒の、日時の数。
///
/// # 契約
/// - 後: 秒を 1 日の秒の数で一度割り、日が負なら引き、他は足す @test(sake::guests varday::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (浮動小数点の計算だけ)
#[flux_rs::spec(fn(i32, u32) -> f64)]
fn serial(days: i32, seconds: u32) -> f64 {
    let part = f64::from(seconds) / DAY;
    if days < 0 { f64::from(days) - part } else { f64::from(days) + part }
}

/// 日時の数 `value` の文字列。
///
/// # 契約
/// - 拒む: 暦の外の数は E_INVALIDARG。NaN は測った答えが壊れているので `Case`
/// - 後: 一番近い秒 (真ん中は繰り上げ) へ丸める。0 の日は時刻だけ、0 時は日だけを書く @test(sake::guests vardate::the_default_host_matches_windows) @test(sake::guests varjapan::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(f64, Locale) -> Result<String, Refused>)]
pub(super) fn show(value: f64, locale: Locale) -> Result<String, Refused> {
    if value.is_nan() {
        return Err(Refused::Case(Oleaut32Case::DateNotNumber));
    }
    if value >= DATE_ABOVE || value <= -657_435.0 {
        return Err(Refused::Invalid);
    }
    let (days, seconds) = split(value);
    let (year, month, day) = calendar(days).ok_or(Refused::Invalid)?;
    let date = match locale {
        Locale::English => format!("{month}/{day}/{year}"),
        Locale::Japanese => format!("{year}/{month:02}/{day:02}"),
    };
    Ok(match (days, seconds) {
        (0, _) => time(seconds, locale),
        (_, 0) => date,
        _ => format!("{date} {}", time(seconds, locale)),
    })
}

/// 日時の数 `value` の、日と、0 時からの秒。
///
/// # 契約
/// - 前: `value` の大きさは 2 の 31 乗より小さい @caller
/// - 後: 秒は 1 日の秒の数より小さい。丸めて 1 日になれば次の日の 0 時 @test(sake::guests vardate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(f64) -> (i64, u64))]
fn split(value: f64) -> (i64, u64) {
    let days = whole(value);
    let days_real = i32::try_from(days).map_or(0.0, f64::from);
    let part = value - days_real;
    let part = if part < 0.0 { -part } else { part };
    let seconds = whole(part * DAY + 0.5).unsigned_abs();
    if seconds >= DAY_SECONDS { (days.saturating_add(1), 0) } else { (days, seconds) }
}

/// 0 の向きへ切り捨てた整数。
///
/// # 契約
/// - 後: 64 ビットに入らなければ 64 ビットの不定値 @test(sake::guests vardate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(f64) -> i64)]
fn whole(value: f64) -> i64 {
    use sake_cpu::ieee::{IntWidth, Mode, Size, to_int};
    to_int(Size::Double, value.to_bits(), Mode::NEAREST, true, IntWidth::Qword).0.cast_signed()
}

/// 0 時から `seconds` 秒の時刻の文字列。
///
/// # 契約
/// - 後: 英語は 12 時間で AM か PM を付け、日本語は 24 時間 @test(sake::guests vardate::the_default_host_matches_windows) @test(sake::guests varjapan::the_default_host_matches_windows)
///
/// 篩型で絞らない: 秒は割るだけ
#[flux_rs::spec(fn(u64, Locale) -> String)]
fn time(seconds: u64, locale: Locale) -> String {
    let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match locale {
        Locale::Japanese => format!("{hour}:{minute:02}:{second:02}"),
        Locale::English => {
            let half = if hour < 12 { "AM" } else { "PM" };
            let clock = if hour % 12 == 0 { 12 } else { hour % 12 };
            format!("{clock}:{minute:02}:{second:02} {half}")
        }
    }
}
