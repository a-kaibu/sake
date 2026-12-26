//! 日時の変換の性質。Windows 実機との照合は sake の guest/dostime.c・guest/trialmisc.c の縦断試験。

use proptest::prelude::*;
use sake_variant::calendar::{DAY_SECONDS, Month, civil, month_length};

use super::{DosTime, SECOND, days_before, from_dos, from_fields, to_dos};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 正しい DOS の日付と時刻は FILETIME を経て元に戻る。
    #[test]
    fn a_valid_dos_stamp_survives_the_round_trip(year in 0u32..128, month in 1u32..=12, day in 1u32..=31, hour in 0u32..24, minute in 0u32..60, half in 0u32..30) {
        prop_assume!(u64::from(day) <= month_length(Month { year: u64::from(year).saturating_add(1980), month: u64::from(month) }));
        let date = year << 9 | month << 5 | day;
        let time = hour << 11 | minute << 5 | half;
        let ticks = from_dos(DosTime { date, time });
        prop_assert_eq!(ticks.and_then(to_dos).map(|(d, t)| (u32::from(d), u32::from(t))), Some((date, time)));
    }

    /// どの日付と時刻の語でも、受け付けるのは暦にある値だけ。
    #[test]
    fn only_calendar_stamps_are_accepted(date in 0u32..=0xFFFF, time in 0u32..=0xFFFF) {
        let (year, month, day) = (u64::from(date >> 9).saturating_add(1980), u64::from(date >> 5 & 0xF), u64::from(date & 0x1F));
        let valid = day >= 1 && day <= month_length(Month { year, month }) && time >> 11 < 24 && (time >> 5 & 0x3F) < 60 && (time & 0x1F) < 30;
        prop_assert_eq!(from_dos(DosTime { date, time }).is_some(), valid);
    }

    /// DOS へ変えた時刻は、元の時刻より前にならず、2 秒より先にも進まない。
    #[test]
    fn rounding_goes_up_to_the_next_even_second(offset in 0u64..40_000_000_000_000_000) {
        let start = from_dos(DosTime { date: 1 << 5 | 1, time: 0 }).unwrap_or_default();
        let ticks = start.saturating_add(offset);
        if let Some((date, time)) = to_dos(ticks) {
            let back = from_dos(DosTime { date: u32::from(date), time: u32::from(time) }).unwrap_or_default();
            prop_assert!(back.checked_sub(ticks).is_some_and(|ahead| ahead < SECOND.saturating_mul(2)));
        }
    }

    /// 暦の欄の FILETIME は、日の数と時刻の和で、日の数を暦に戻すと同じ日付になる。
    #[test]
    fn days_before_inverts_the_calendar(year in 1601u64..=30827, month in 1u64..=12, day in 1u64..=31, millis in 0u64..1000) {
        prop_assume!(day <= month_length(Month { year, month }));
        let days = days_before(Month { year, month }).saturating_add(day).saturating_sub(1);
        prop_assert_eq!(civil(days), (year, month, day));
        prop_assert_eq!(from_fields(&[year, month, 0, day, 0, 0, 0, millis]), Some(days.saturating_mul(DAY_SECONDS).saturating_mul(SECOND).saturating_add(millis.saturating_mul(SECOND / 1000))));
    }
}
