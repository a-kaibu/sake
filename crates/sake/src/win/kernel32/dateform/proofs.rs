//! 旗と欄の範囲と暦の決まりの証明。Windows 実機との照合は guest/datefmt.c と guest/eradate.c の縦断試験。

use super::render::{Date, DateStyle, Time};
use super::{DateFlags, LEFT_MARK, RIGHT_MARK, date_flags, time_flags};

/// 全ての旗で、受け付けるのは書式を選ぶ旗と向きの旗が高々一つで知らない旗が無いときだけ (LOCALE_USE_CP_ACP の 0x40000000 は知っている旗)。書式を渡すと選ぶ旗と上書きの旗は断る。
#[kani::proof]
#[kani::unwind(1)]
fn date_flag_rules() {
    let flags: u32 = kani::any();
    let given: bool = kani::any();
    let wide: bool = kani::any();
    let choosing = (flags & 0xB).count_ones();
    let directions = (flags & 0x70).count_ones();
    let known = flags & 0x3FFF_FF80 == 0;
    let narrow = !wide && flags & 0x30 != 0;
    let clash = given && (choosing > 0 || flags >> 31 != 0);
    match date_flags(flags, given, wide) {
        None => assert!(!known || choosing > 1 || directions > 1 || narrow || clash),
        Some(DateFlags { style, eras, mark }) => {
            assert!(known && choosing <= 1 && directions <= 1 && !narrow && !clash);
            assert!((style == DateStyle::Long) == (flags & 2 != 0));
            assert!((style == DateStyle::YearMonth) == (flags & 8 != 0));
            assert!(eras == (flags & 4 != 0));
            assert!((mark == Some(RIGHT_MARK)) == (flags & 0x20 != 0));
            assert!((mark == Some(LEFT_MARK)) == (flags & 0x50 != 0));
        }
    }
}

/// 全ての旗で、受け付けるのは下の四つと、書式を渡さないときの上書きの旗だけ。
#[kani::proof]
#[kani::unwind(1)]
fn time_flag_rules() {
    let flags: u32 = kani::any();
    let given: bool = kani::any();
    let accepted = time_flags(flags, given);
    assert!(accepted.is_some() == (flags & 0x3FFF_FFF0 == 0 && !(given && flags >> 31 != 0)));
    if let Some((omit, twenty_four)) = accepted {
        let read = u32::from(omit.minutes) | u32::from(omit.seconds) << 1 | u32::from(omit.marker) << 2 | u32::from(twenty_four) << 3;
        assert!(read == flags & 0xF);
    }
}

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
    assert!(Date::checked(year, month, day).is_some() == valid);
}

/// 全ての欄の値で、時刻になるのは範囲の中だけで、秒は 60 も含む。
#[kani::proof]
#[kani::unwind(5)]
fn leap_seconds_are_times() {
    let [hour, minute, second, milliseconds] = [kani::any::<u16>(), kani::any(), kani::any(), kani::any()].map(u64::from);
    let valid = hour <= 23 && minute <= 59 && second <= 60 && milliseconds <= 999;
    assert!(Time::checked(hour, minute, second, milliseconds).is_some() == valid);
}
