//! 暦の計算 (`gmtime_r`・`timegm`・`strftime`)。どれも協定世界時で、C のロケール。

use sake_num::{Absent, OrAbsent as _};

mod format;
mod parse;
pub use format::{Zoned, format};
pub use parse::{Parsed, Request, parse};

/// 一日の秒の数。
const DAY: i64 = 86_400;
/// グレゴリオ暦の 400 年の日の数。
const ERA: i64 = 146_097;
/// 0000 年 3 月 1 日から 1970 年 1 月 1 日までの日の数。
const EPOCH: i64 = 719_468;
/// `struct tm` の大きさ。
pub const SIZE: usize = 56;

const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// `struct tm` の数の欄。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tm {
    /// 秒。
    pub second: i32,
    /// 分。
    pub minute: i32,
    /// 時。
    pub hour: i32,
    /// 月の日 (1 から)。
    pub day: i32,
    /// 月 (0 から)。
    pub month: i32,
    /// 1900 年からの年。
    pub year: i32,
    /// 曜日 (日曜日が 0)。
    pub weekday: i32,
    /// 年の日 (0 から)。
    pub yearday: i32,
    /// 夏時間の旗。
    pub summer: i32,
    /// 協定世界時から地方時を引いた秒の逆 (`tm_gmtoff`)。
    pub offset: i64,
}

impl Tm {
    /// ゲストの `struct tm` の先頭 48 バイトを読む。
    ///
    /// # 契約
    /// - 後: [`Tm::write`] で書いたバイトから同じ欄 @test(a_structure_is_read_back)
    #[must_use]
    pub fn read(bytes: &[u8; SIZE]) -> Tm {
        let word = |at: usize| bytes.get(at..).and_then(|rest| rest.first_chunk()).map(|word| i32::from_le_bytes(*word)).absent(Absent::PastEnd, 0);
        let offset = bytes.get(40..).and_then(|rest| rest.first_chunk()).map(|long| i64::from_le_bytes(*long)).absent(Absent::PastEnd, 0);
        Tm { second: word(0), minute: word(4), hour: word(8), day: word(12), month: word(16), year: word(20), weekday: word(24), yearday: word(28), summer: word(32), offset }
    }

    /// ゲストの `struct tm` を作る。`zone` は `tm_zone` の指す番地。
    ///
    /// # 契約
    /// - 後: 九つの `int`、詰め物、`tm_gmtoff`、`tm_zone` の順の 56 バイト @test(a_structure_is_read_back)
    #[must_use]
    pub fn write(&self, zone: u64) -> Vec<u8> {
        let words = [self.second, self.minute, self.hour, self.day, self.month, self.year, self.weekday, self.yearday, self.summer, 0];
        let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        bytes.extend_from_slice(&self.offset.to_le_bytes());
        bytes.extend_from_slice(&zone.to_le_bytes());
        bytes
    }
}

/// 1970 年 1 月 1 日から、`year` 年 `month` 月 (1 から 12) の 1 日までの日の数。
const fn days_before(year: i64, month: i64) -> i64 {
    // (3 月を年の始まりにすると、閏の日が年の終わりになる)
    let year = if month <= 2 { year.saturating_sub(1) } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let from_march = month.saturating_add(9) % 12;
    let of_year = from_march.saturating_mul(153).saturating_add(2) / 5;
    let days = of_era.saturating_mul(365).saturating_add(of_era / 4).saturating_sub(of_era / 100).saturating_add(of_year);
    era.saturating_mul(ERA).saturating_add(days).saturating_sub(EPOCH)
}

/// 1970 年 1 月 1 日から `days` 日の年と月 (1 から 12) と日。
fn date(days: i64) -> (i64, i64, i64) {
    let days = days.saturating_add(EPOCH);
    let of_era = days.rem_euclid(ERA);
    let year_of_era = of_era.saturating_sub(of_era / 1460).saturating_add(of_era / 36_524).saturating_sub(of_era / 146_096) / 365;
    let of_year = of_era.saturating_sub(year_of_era.saturating_mul(365).saturating_add(year_of_era / 4).saturating_sub(year_of_era / 100));
    let from_march = of_year.saturating_mul(5).saturating_add(2) / 153;
    let day = of_year.saturating_sub(from_march.saturating_mul(153).saturating_add(2) / 5).saturating_add(1);
    let month = if from_march < 10 { from_march.saturating_add(3) } else { from_march.saturating_sub(9) };
    let year = days.div_euclid(ERA).saturating_mul(400).saturating_add(year_of_era).saturating_add(i64::from(month <= 2));
    (year, month, day)
}

/// 下の 32 ビット。収まることが分かっている数に使う。
const fn narrow(value: i64) -> i32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

/// `gmtime_r`: 1970 年からの秒 `seconds` の欄。年が `int` に収まらなければ `None`。
///
/// # 契約
/// - 後: [`seconds`] で元の秒に戻る @test(a_time_is_broken_down_and_put_back)
#[must_use]
pub fn broken_down(seconds: i64) -> Option<Tm> {
    let days = seconds.div_euclid(DAY);
    let rest = seconds.rem_euclid(DAY);
    let (year, month, day) = date(days);
    let since = i32::try_from(year.checked_sub(1900)?).ok()?;
    Some(Tm {
        second: narrow(rest % 60),
        minute: narrow(rest / 60 % 60),
        hour: narrow(rest / 3600),
        day: narrow(day),
        month: narrow(month.saturating_sub(1)),
        year: since,
        // (1970 年 1 月 1 日は木曜日)
        weekday: narrow(days.rem_euclid(7).saturating_add(4) % 7),
        yearday: narrow(days.saturating_sub(days_before(year, 1))),
        summer: 0,
        offset: 0,
    })
}

/// `timegm`: 欄の指す 1970 年からの秒。範囲を外れた欄は繰り上げる (曜日と年の日は見ない)。
///
/// # 契約
/// - 後: 秒を一つ増やすと一つ後の秒 @test(an_extra_second_is_one_later)
#[must_use]
pub fn seconds(tm: &Tm) -> i64 {
    let month = i64::from(tm.month);
    let year = i64::from(tm.year).saturating_add(1900).saturating_add(month.div_euclid(12));
    let days = days_before(year, month.rem_euclid(12).saturating_add(1)).saturating_add(i64::from(tm.day)).saturating_sub(1);
    days.saturating_mul(DAY).saturating_add(i64::from(tm.hour).saturating_mul(3600)).saturating_add(i64::from(tm.minute).saturating_mul(60)).saturating_add(i64::from(tm.second))
}

/// 欄の秒を `second` にした時刻が 1900 年より前でなく、年が `int` に収まるか。
fn from_1900(tm: &Tm, second: i32) -> bool {
    broken_down(seconds(&Tm { second, ..*tm })).is_some_and(|fields| fields.year >= 0)
}

/// macOS の `timegm` と `mktime` の答え。`None` は -1。秒が範囲の外なら、秒を除いて繰り上げた分か、秒まで繰り上げた時刻の
/// どちらかが 1900 年以後ならよい (tzcode は秒を除いて調べ、だめなら秒も繰り上げて調べ直す)。
///
/// # 契約
/// - 後: 受ける欄では [`seconds`] と同じ秒で、[`broken_down`] できる @test(a_time_before_1900_is_refused)
#[must_use]
pub fn timegm(tm: &Tm) -> Option<i64> {
    let whole = if (0..60).contains(&tm.second) { tm.second } else { 0 };
    let time = seconds(tm);
    broken_down(time)?;
    (from_1900(tm, whole) || from_1900(tm, tm.second)).then_some(time)
}

#[cfg(test)]
mod tests;
