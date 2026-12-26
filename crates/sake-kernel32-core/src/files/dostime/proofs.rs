//! SystemTimeToFileTime の欄の確かめ方 (`time_fields`) の全ての欄の値についての性質と、決まった日時の
//! FILETIME (`from_fields`)。日の数の数え方の全ての日付と Windows 実機との照合は guest/trialmisc.c・
//! guest/dostime.c の縦断試験。

use super::{Clock, Date, SECOND, SYSTEM_YEARS, TimeFields, from_fields, time_fields};
use sake_variant::calendar::{Month, month_length};

/// 範囲: time_fields の全 u64 の 8 欄と 7 欄。範囲の確かめ。決まった 4 つの日時の FILETIME。
#[kani::proof]
#[kani::unwind(13)]
fn system_time_fields() {
    let fields: [u64; 8] = kani::any();
    let [year, month, _weekday, day, hour, minute, second, milliseconds] = fields;
    let valid = SYSTEM_YEARS.contains(&year)
        && day >= 1
        && day <= month_length(Month { year, month })
        && hour < 24
        && minute < 60
        && second < 60
        && milliseconds < 1000;
    match time_fields(&fields) {
        None => assert!(!valid),
        Some(checked) => {
            assert!(valid);
            // 曜日は見ずに、他の欄をそのまま渡す。
            assert_eq!(checked, TimeFields { date: Date { year, month, day }, time: Clock { hour, minute, second }, milliseconds });
        }
    }
    // 欄の数が 8 でなければ None。
    assert!(time_fields(&fields[..7]).is_none());
    // 1601 年 1 月 1 日 0 時が 0、ミリ秒は 10000 単位、閏年の 2 月 29 日の翌日は 3 月 1 日。
    assert_eq!(from_fields(&[1601, 1, 0, 1, 0, 0, 0, 0]), Some(0));
    assert_eq!(from_fields(&[1601, 1, 0, 1, 0, 0, 1, 1]), Some(SECOND + SECOND / 1000));
    let leap_day = from_fields(&[2024, 2, 0, 29, 0, 0, 0, 0]);
    assert_eq!(from_fields(&[2024, 3, 0, 1, 0, 0, 0, 0]), leap_day.map(|ticks| ticks + 86_400 * SECOND));
}
