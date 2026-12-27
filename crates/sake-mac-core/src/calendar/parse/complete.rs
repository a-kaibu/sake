//! 読み終えた後の、ほかの欄から決まる欄。

use super::super::{broken_down, days_before, narrow, seconds};
use super::Reading;

/// 一週の日の数。
const WEEK: i32 = 7;

/// その年の 1 月 1 日の日 (1970 年 1 月 1 日から)。
const fn new_year(year: i64) -> i64 {
    days_before(year, 1)
}

/// その年の `month` 月 (0 から 12) の 1 日の、年の日。
fn before(year: i64, month: i32) -> i32 {
    let first = if month >= 12 { new_year(year.saturating_add(1)) } else { days_before(year, i64::from(month).saturating_add(1)) };
    narrow(first.saturating_sub(new_year(year)))
}

impl Reading<'_> {
    fn full_year(&self) -> i64 {
        i64::from(self.tm.year).saturating_add(1900)
    }

    /// その年の 1 月 1 日の曜日 (日曜日が 0。1970 年 1 月 1 日は木曜日)。
    fn new_year_weekday(&self) -> i32 {
        narrow(new_year(self.full_year()).saturating_add(4).rem_euclid(7))
    }

    /// 月と日か、週と曜日から年の日を決める。無い週は失敗。
    fn yearday_of_date(&mut self) -> Option<()> {
        if self.seen.month && self.seen.day {
            self.tm.yearday = before(self.full_year(), self.tm.month).saturating_add(self.tm.day).saturating_sub(1);
            self.seen.yearday = true;
            return Some(());
        }
        let Some(week) = self.week else { return Some(()) };
        let start = self.new_year_weekday();
        // (週の始まりの曜日で始まる年には 0 週が無い)
        if week.number == 0 && start == week.first {
            return None;
        }
        if !self.seen.weekday {
            self.weekday(week.first);
        }
        let to_first = WEEK.saturating_sub(start).saturating_add(week.first) % WEEK;
        let within = self.tm.weekday.saturating_sub(week.first).saturating_add(WEEK) % WEEK;
        let yearday = week.number.saturating_sub(1).saturating_mul(WEEK).saturating_add(to_first).saturating_add(within);
        if yearday < 0 {
            return None;
        }
        self.tm.yearday = yearday;
        self.seen.yearday = true;
        Some(())
    }

    /// 年があれば、残りの日付の欄を決める。
    pub(super) fn complete(&mut self) -> Option<()> {
        if !self.seen.year {
            return Some(());
        }
        if !self.seen.yearday {
            self.yearday_of_date()?;
        }
        if !self.seen.yearday {
            return Some(());
        }
        if !self.seen.month {
            let mut month = 0_i32;
            while month < 12 && self.tm.yearday >= before(self.full_year(), month.saturating_add(1)) {
                month = month.saturating_add(1);
            }
            // (年の終わりを越えた日は次の年の 1 月)
            if month == 12 {
                self.tm.yearday = self.tm.yearday.saturating_sub(before(self.full_year(), 12));
                self.tm.year = self.tm.year.saturating_add(1);
                month = 0;
            }
            self.month(month);
        }
        if !self.seen.day {
            self.tm.day = self.tm.yearday.saturating_sub(before(self.full_year(), self.tm.month)).saturating_add(1);
        }
        if !self.seen.weekday {
            let weekday = self.new_year_weekday().saturating_add(self.tm.yearday) % WEEK;
            self.weekday(weekday);
        }
        Some(())
    }

    /// 地域が協定世界時と分かったら、欄を時刻から作り直す。
    pub(super) fn normalize(&mut self) -> Option<()> {
        if self.universal {
            self.tm = broken_down(seconds(&self.tm).saturating_sub(i64::from(self.east)))?;
        }
        Some(())
    }
}
