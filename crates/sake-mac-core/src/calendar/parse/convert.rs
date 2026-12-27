//! 変換の文字ごとの読み方。

use sake_num::{Absent, OrAbsent as _};

use super::super::broken_down;
use super::scan::Table;
use super::{Reading, Seen, Week, blank};

impl Reading<'_> {
    /// `%C`・`%y`・`%Y`。
    fn year_part(&mut self, conversion: u8) -> Option<()> {
        match conversion {
            b'C' => {
                let century = self.signed(2)?;
                self.century = Some(century);
                self.tm.year = century.saturating_mul(100).saturating_add(self.of_century.absent(Absent::Omitted, 0)).saturating_sub(1900);
            }
            b'y' | b'Y' if self.ends_field() => return Some(()),
            b'y' => {
                let year = self.signed(2)?;
                self.of_century = Some(year);
                let century = match self.century {
                    Some(century) => century.saturating_mul(100),
                    None if year < 69 => 2000,
                    None => 1900,
                };
                self.tm.year = century.saturating_add(year).saturating_sub(1900);
            }
            _ => {
                self.tm.year = self.signed(4)?.saturating_sub(1900);
                self.century = None;
                self.of_century = None;
            }
        }
        self.seen.year = true;
        Some(())
    }

    /// `%z`: 符号と 4 桁。
    fn zone_offset(&mut self) -> Option<()> {
        let sign = self.sign()?;
        let (read, value) = self.digits(4);
        if read != 4 {
            return None;
        }
        let seconds = (value / 100).saturating_mul(3600).saturating_add((value % 100).saturating_mul(60));
        self.east = if sign == b'-' { seconds.saturating_neg() } else { seconds };
        self.tm.offset = i64::from(self.east);
        self.universal = true;
        Some(())
    }

    /// `%Z`: 大文字の並びが "GMT" か "UTC"。
    fn zone_name(&mut self) -> Option<()> {
        let start = self.at;
        while self.peek().is_some_and(|byte| byte.is_ascii_uppercase()) {
            self.advance(1);
        }
        match self.text.get(start..self.at)? {
            b"GMT" => self.universal = true,
            b"UTC" => self.tm.summer = 0,
            _ => return None,
        }
        Some(())
    }

    /// `%s`: `strtol` のように読み、数字が無ければ文を進めずに 0。
    fn since_1970(&mut self) -> Option<()> {
        let start = self.at;
        self.skip_blanks();
        let negative = self.sign() == Some(b'-');
        let mut time = 0_i64;
        let mut read = false;
        while let Some(digit) = self.digit() {
            let digit = i64::from(if negative { digit.saturating_neg() } else { digit });
            time = time.checked_mul(10)?.checked_add(digit)?;
            read = true;
        }
        if !read {
            self.at = start;
        }
        self.tm = broken_down(time)?;
        self.seen = Seen { year: true, month: true, day: true, yearday: true, weekday: true };
        self.universal = true;
        Some(())
    }

    /// `%p`: 読んである時を午前か午後にする。
    fn half_of_day(&mut self) -> Option<()> {
        let afternoon = if self.starts_with("am", 2) {
            false
        } else if self.starts_with("pm", 2) {
            true
        } else {
            return None;
        };
        if self.tm.hour > 12 {
            return None;
        }
        if afternoon && self.tm.hour != 12 {
            self.tm.hour = self.tm.hour.saturating_add(12);
        } else if !afternoon && self.tm.hour == 12 {
            self.tm.hour = 0;
        }
        Some(())
    }

    fn time_of_day(&mut self, conversion: u8) -> Option<()> {
        match conversion {
            b'H' | b'k' => self.tm.hour = self.number(2, 23)?,
            b'I' | b'l' => self.tm.hour = self.number(2, 12)?,
            b'M' if !self.ends_field() => self.tm.minute = self.number(2, 59)?,
            b'S' if !self.ends_field() => self.tm.second = self.number(2, 60)?,
            _ => {}
        }
        Some(())
    }

    pub(super) const fn weekday(&mut self, weekday: i32) {
        self.tm.weekday = weekday;
        self.seen.weekday = true;
    }

    pub(super) const fn month(&mut self, month: i32) {
        self.tm.month = month;
        self.seen.month = true;
    }

    /// `%d` は空白を一つ、`%e` は二つまで飛ばす。
    fn day(&mut self, blanks: u32) -> Option<()> {
        for _ in 0..blanks {
            if self.blank_next() {
                self.advance(1);
            }
        }
        self.tm.day = self.number(2, 31)?;
        self.seen.day = true;
        Some(())
    }

    fn date_part(&mut self, conversion: u8) -> Option<()> {
        match conversion {
            b'a' | b'A' => {
                let weekday = self.name(Table::Weekdays)?;
                self.weekday(weekday);
            }
            b'w' => {
                let weekday = self.number(1, 6)?;
                self.weekday(weekday);
            }
            b'u' => {
                let weekday = self.counted(1, 7)?;
                self.weekday(weekday % 7);
            }
            b'b' | b'B' | b'h' => {
                let month = self.name(Table::Months)?;
                self.month(month);
            }
            b'm' => {
                let month = self.counted(2, 12)?;
                self.month(month.saturating_sub(1));
            }
            b'd' => self.day(1)?,
            b'e' => self.day(2)?,
            b'j' => {
                self.tm.yearday = self.counted(3, 366)?.saturating_sub(1);
                self.seen.yearday = true;
            }
            b'U' => self.week = Some(Week { number: self.number(2, 53)?, first: 0 }),
            b'W' => self.week = Some(Week { number: self.number(2, 53)?, first: 1 }),
            // (`%V` は読むだけで欄を変えない)
            _ => {
                self.counted(2, 53)?;
            }
        }
        Some(())
    }

    fn convert(&mut self, conversion: u8) -> Option<()> {
        match conversion {
            b'%' => self.take(b'%'),
            b'c' => self.run(b"%a %b %e %H:%M:%S %Y"),
            b'D' | b'x' => self.run(b"%m/%d/%y"),
            b'F' => self.run(b"%Y-%m-%d"),
            b'R' => self.run(b"%H:%M"),
            b'T' | b'X' => self.run(b"%H:%M:%S"),
            b'r' => self.run(b"%I:%M:%S %p"),
            b'n' | b't' => {
                self.skip_blanks();
                Some(())
            }
            b'C' | b'y' | b'Y' => self.year_part(conversion),
            b'H' | b'k' | b'I' | b'l' | b'M' | b'S' => self.time_of_day(conversion),
            b'a' | b'A' | b'w' | b'u' | b'b' | b'B' | b'h' | b'm' | b'd' | b'e' | b'j' | b'U' | b'W' | b'V' => self.date_part(conversion),
            b'p' => self.half_of_day(),
            b's' => self.since_1970(),
            b'z' => self.zone_offset(),
            b'Z' => self.zone_name(),
            _ => None,
        }
    }

    pub(super) fn run(&mut self, pattern: &[u8]) -> Option<()> {
        let mut rest = pattern;
        while let Some((&wanted, after)) = rest.split_first() {
            rest = after;
            if blank(wanted) {
                self.skip_blanks();
            } else if wanted == b'%' {
                // (`E` と `O` の修飾は飛ばす)
                loop {
                    let (&conversion, after) = rest.split_first()?;
                    rest = after;
                    if conversion != b'E' && conversion != b'O' {
                        self.convert(conversion)?;
                        break;
                    }
                }
            } else {
                self.take(wanted)?;
            }
        }
        Some(())
    }
}
