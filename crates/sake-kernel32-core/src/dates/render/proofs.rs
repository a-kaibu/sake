//! 欄の範囲の決まりの証明。Windows 実機との照合は guest/datefmt.c の縦断試験。

use super::{Clock, Date, Time};

/// 全ての欄の値で、日付になるのはグレゴリオ暦に在る日だけ。
#[kani::proof]
#[kani::unwind(5)]
fn only_calendar_days_are_dates() {
    let [year, month, day] = [kani::any::<u16>(), kani::any(), kani::any()].map(u64::from);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    let valid = year >= 1601 && year <= 30827 && day >= 1 && day <= last;
    assert!(Date::checked(Date { year, month, day }).is_some() == valid);
}

/// 全ての欄の値で、時刻になるのは範囲の中だけで、秒は 60 も含む。
#[kani::proof]
#[kani::unwind(5)]
fn leap_seconds_are_times() {
    let [hour, minute, second, milliseconds] = [kani::any::<u16>(), kani::any(), kani::any(), kani::any()].map(u64::from);
    let valid = hour <= 23 && minute <= 59 && second <= 60 && milliseconds <= 999;
    assert!(Time::checked(Clock { hour, minute, second, milliseconds }).is_some() == valid);
}
