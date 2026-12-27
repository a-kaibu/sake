//! `strptime` の読み取り (C のロケール、協定世界時。FreeBSD の変換を macOS で測って直した形。値は kikizake の組 dynamic)。

use sake_num::{Absent, OrAbsent as _};

use super::{MONTHS, Tm, WEEKDAYS};

mod complete;

/// 読む文と書式。
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// 読む文 (終わりの 0 は含まない)。
    pub text: &'a [u8],
    /// 書式 (終わりの 0 は含まない)。
    pub pattern: &'a [u8],
}

/// 読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parsed {
    /// 呼び出しの後の欄。失敗しても、それまでに読んだ欄は変わっている。
    pub tm: Tm,
    /// 読んだバイトの数。失敗は `None`。
    pub used: Option<usize>,
    /// 欄を時刻から作り直したか (`tm_zone` が変わる)。
    pub universal: bool,
}

/// 文の中で与えられた日付の欄。
#[derive(Clone, Copy, Default)]
struct Seen {
    year: bool,
    month: bool,
    day: bool,
    yearday: bool,
    weekday: bool,
}

/// 週の番号と、その週が始まる曜日。
#[derive(Clone, Copy)]
struct Week {
    number: i32,
    first: i32,
}

struct Reading<'a> {
    text: &'a [u8],
    at: usize,
    tm: Tm,
    seen: Seen,
    century: Option<i32>,
    of_century: Option<i32>,
    week: Option<Week>,
    /// `%z` の与えた、協定世界時より東の秒。
    east: i32,
    universal: bool,
}

/// C のロケールの空白。
const fn blank(byte: u8) -> bool {
    matches!(byte, b' ' | 9..=13)
}

/// 曜日か月の名前の表。
#[derive(Clone, Copy)]
enum Table {
    Weekdays,
    Months,
}

impl Reading<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    const fn advance(&mut self, by: usize) {
        self.at = self.at.saturating_add(by);
    }

    fn take(&mut self, wanted: u8) -> Option<()> {
        (self.peek() == Some(wanted)).then(|| self.advance(1))
    }

    fn blank_next(&self) -> bool {
        self.peek().is_some_and(blank)
    }

    fn skip_blanks(&mut self) {
        while self.blank_next() {
            self.advance(1);
        }
    }

    /// 文の終わりか空白 (秒・分・年の欄は何も読まずに成り立つ)。
    fn ends_field(&self) -> bool {
        self.peek().is_none() || self.blank_next()
    }

    fn sign(&mut self) -> Option<u8> {
        let sign = self.peek().filter(|&byte| byte == b'+' || byte == b'-')?;
        self.advance(1);
        Some(sign)
    }

    fn digit(&mut self) -> Option<i32> {
        let digit = self.peek().filter(u8::is_ascii_digit)?;
        self.advance(1);
        Some(i32::from(digit.saturating_sub(b'0')))
    }

    /// `width` 桁までの数字と、読んだ桁の数。
    fn digits(&mut self, width: u32) -> (u32, i32) {
        let mut read = 0;
        let mut value = 0_i32;
        while read < width {
            let Some(digit) = self.digit() else { break };
            value = value.saturating_mul(10).saturating_add(digit);
            read = u32::saturating_add(read, 1);
        }
        (read, value)
    }

    /// 1 桁以上 `width` 桁以下で、`most` 以下の数。
    fn number(&mut self, width: u32, most: i32) -> Option<i32> {
        let (read, value) = self.digits(width);
        (read > 0 && value <= most).then_some(value)
    }

    /// 1 以上の [`Reading::number`]。
    fn counted(&mut self, width: u32, most: i32) -> Option<i32> {
        self.number(width, most).filter(|&value| value > 0)
    }

    /// 年の部分: 符号も桁の数に入り、符号だけでもよい (0)。
    fn signed(&mut self, width: u32) -> Option<i32> {
        let sign = self.sign();
        let (read, value) = self.digits(width.saturating_sub(u32::from(sign.is_some())));
        if sign.is_none() && read == 0 {
            return None;
        }
        Some(if sign == Some(b'-') { value.saturating_neg() } else { value })
    }

    /// `length` バイトが名前の先頭と大文字小文字を除いて同じか。
    fn starts_with(&mut self, name: &str, length: usize) -> bool {
        let Some(text) = self.text.get(self.at..self.at.saturating_add(length)) else { return false };
        let found = name.as_bytes().get(..length).is_some_and(|wanted| text.eq_ignore_ascii_case(wanted));
        if found {
            self.advance(length);
        }
        found
    }

    /// 曜日や月の名前の番号。全体を先に調べ、次に先頭の三文字。
    fn name(&mut self, table: Table) -> Option<i32> {
        let names: &[&str] = match table {
            Table::Weekdays => &WEEKDAYS,
            Table::Months => &MONTHS,
        };
        for full in [true, false] {
            let mut number = 0_i32;
            for name in names {
                if self.starts_with(name, if full { name.len() } else { 3 }) {
                    return Some(number);
                }
                number = number.saturating_add(1);
            }
        }
        None
    }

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
        self.tm = super::broken_down(time)?;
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

    fn weekday(&mut self, weekday: i32) {
        self.tm.weekday = weekday;
        self.seen.weekday = true;
    }

    fn month(&mut self, month: i32) {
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

    fn run(&mut self, pattern: &[u8]) -> Option<()> {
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

/// `strptime`: `request` の文を書式で読み、`tm` の欄を埋める。
///
/// # 契約
/// - 後: 読んだ数は文の長さ以下 @test(never_reads_past_the_text)
/// - 後: `strftime` の書いた日時は同じ欄に読める @test(what_strftime_writes_is_read_back)
#[must_use]
pub fn parse(request: Request<'_>, tm: Tm) -> Parsed {
    let mut reading = Reading { text: request.text, at: 0, tm, seen: Seen::default(), century: None, of_century: None, week: None, east: 0, universal: false };
    let done = reading.run(request.pattern).and_then(|()| reading.complete()).and_then(|()| reading.normalize());
    Parsed { tm: reading.tm, used: done.map(|()| reading.at), universal: done.is_some() && reading.universal }
}

#[cfg(test)]
mod tests;
