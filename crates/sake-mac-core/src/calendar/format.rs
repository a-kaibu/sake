//! `strftime` の変換 (FreeBSD 由来の C のロケールの形。値は kikizake の組 dynamic)。

use sake_num::{Absent, OrAbsent as _};

use super::{MONTHS, Tm, WEEKDAYS, timegm};

/// 書式を当てる時刻と、その地域の名前。
#[derive(Clone, Copy, Debug)]
pub struct Zoned<'a> {
    /// 欄。
    pub tm: Tm,
    /// `tm_zone` の指す名前。NULL なら `None`。
    pub zone: Option<&'a [u8]>,
}

/// 名前の表の `at` 番目。範囲の外は "?"。
fn name(names: &[&'static str], at: i32) -> &'static str {
    usize::try_from(at).ok().and_then(|at| names.get(at)).copied().absent(Absent::PastEnd, "?")
}

/// 名前の先頭の三文字。
fn short(name: &'static str) -> &'static str {
    name.get(..3).absent(Absent::PastEnd, name)
}

/// 年の書く所。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Digits {
    /// 世紀 (`%C`)。
    Century,
    /// 下の二桁 (`%y`・`%g`)。
    Rest,
    /// 両方 (`%Y`・`%G`)。
    Both,
}

/// 年の `digits` の所: 世紀と下の二桁を別々に書く。
fn year(out: &mut Vec<u8>, since: i32, digits: Digits) {
    let since = i64::from(since);
    // (1900 の下の二桁は 0 なので、下の二桁は `since` のもの)
    let trail = since % 100;
    let mut lead = (since / 100).saturating_add(19);
    let mut trail = trail;
    if trail < 0 && lead > 0 {
        trail = trail.saturating_add(100);
        lead = lead.saturating_sub(1);
    } else if lead < 0 && trail > 0 {
        trail = trail.saturating_sub(100);
        lead = lead.saturating_add(1);
    }
    if digits != Digits::Rest {
        let text = if lead == 0 && trail < 0 { "-0".to_owned() } else { format!("{lead:02}") };
        out.extend_from_slice(text.as_bytes());
    }
    if digits != Digits::Century {
        out.extend_from_slice(format!("{:02}", trail.unsigned_abs()).as_bytes());
    }
}

/// `since` 年 (1900 年から) が閏年。
const fn leap(since: i64) -> bool {
    let year = since.saturating_add(1900);
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// ISO 8601 の週の年 (1900 年から) と週の番号。
fn week(tm: &Tm) -> (i64, i64) {
    let mut since = i64::from(tm.year);
    let mut day = i64::from(tm.yearday);
    let weekday = i64::from(tm.weekday);
    // (どの年も、一回か二回で週の年が決まる)
    for _ in 0..3 {
        let length = if leap(since) { 366 } else { 365 };
        // (この年の一つ目の週が始まる年の日。-3 から 3)
        let first = (day.saturating_add(11).saturating_sub(weekday) % 7).saturating_sub(3);
        let mut next = first.saturating_sub(length % 7);
        if next < -3 {
            next = next.saturating_add(7);
        }
        next = next.saturating_add(length);
        if day >= next {
            return (since.saturating_add(1), 1);
        }
        if day >= first {
            return (since, (day.saturating_sub(first) / 7).saturating_add(1));
        }
        since = since.saturating_sub(1);
        day = day.saturating_add(if leap(since) { 366 } else { 365 });
    }
    (since, 1)
}

/// 年の週の番号 (`%U`・`%W`)。`from` は週の始まりの曜日から数えた今日の位置。
const fn counted(yearday: i32, from: i32) -> i32 {
    yearday.saturating_add(7).saturating_sub(from) / 7
}

/// 変換 `conversion` を一つ書く。
fn convert(out: &mut Vec<u8>, conversion: u8, at: Zoned<'_>) {
    let tm = at.tm;
    let twelve = match tm.hour % 12 {
        0 => 12,
        hour => hour,
    };
    let text = |out: &mut Vec<u8>, text: String| out.extend_from_slice(text.as_bytes());
    let compound = |out: &mut Vec<u8>, pattern: &str| expand(out, pattern.as_bytes(), at);
    match conversion {
        b'A' => out.extend_from_slice(name(&WEEKDAYS, tm.weekday).as_bytes()),
        b'a' => out.extend_from_slice(short(name(&WEEKDAYS, tm.weekday)).as_bytes()),
        b'B' => out.extend_from_slice(name(&MONTHS, tm.month).as_bytes()),
        b'b' | b'h' => out.extend_from_slice(short(name(&MONTHS, tm.month)).as_bytes()),
        b'C' => year(out, tm.year, Digits::Century),
        b'c' => compound(out, "%a %b %e %H:%M:%S %Y"),
        b'D' | b'x' => compound(out, "%m/%d/%y"),
        b'd' => text(out, format!("{:02}", tm.day)),
        b'e' => text(out, format!("{:2}", tm.day)),
        b'F' => compound(out, "%Y-%m-%d"),
        b'H' => text(out, format!("{:02}", tm.hour)),
        b'I' => text(out, format!("{twelve:02}")),
        b'j' => text(out, format!("{:03}", tm.yearday.saturating_add(1))),
        b'k' => text(out, format!("{:2}", tm.hour)),
        b'l' => text(out, format!("{twelve:2}")),
        b'M' => text(out, format!("{:02}", tm.minute)),
        b'm' => text(out, format!("{:02}", tm.month.saturating_add(1))),
        b'n' => out.push(b'\n'),
        b'p' => out.extend_from_slice(if tm.hour >= 12 { b"PM" } else { b"AM" }),
        b'R' => compound(out, "%H:%M"),
        b'r' => compound(out, "%I:%M:%S %p"),
        b'S' => text(out, format!("{:02}", tm.second)),
        b's' => text(out, format!("{}", timegm(&tm).absent(Absent::Omitted, -1))),
        b'T' | b'X' => compound(out, "%H:%M:%S"),
        b't' => out.push(b'\t'),
        b'U' => text(out, format!("{:02}", counted(tm.yearday, tm.weekday))),
        b'u' => text(out, format!("{}", if tm.weekday == 0 { 7 } else { tm.weekday })),
        b'V' => text(out, format!("{:02}", week(&tm).1)),
        b'G' => year(out, narrowed(week(&tm).0), Digits::Both),
        b'g' => year(out, narrowed(week(&tm).0), Digits::Rest),
        b'v' => compound(out, "%e-%b-%Y"),
        b'W' => text(out, format!("{:02}", counted(tm.yearday, tm.weekday.saturating_add(6) % 7))),
        b'w' => text(out, format!("{}", tm.weekday)),
        b'y' => year(out, tm.year, Digits::Rest),
        b'Y' => year(out, tm.year, Digits::Both),
        b'Z' => zone(out, at),
        // (`%z` は `tm_gmtoff` でなく地域の時刻の差。ゲストは協定世界時。夏時間の旗が負なら何も書かない)
        b'z' if tm.summer >= 0 => out.extend_from_slice(b"+0000"),
        b'z' => {}
        b'+' => compound(out, "%a %b %e %H:%M:%S %Z %Y"),
        // (知らない変換は、その文字を書く。`%%` もこの形)
        other => out.push(other),
    }
}

/// `%Z`: `tm_zone` の名前。NULL なら `tzname[tm_isdst != 0]` で、夏時間の無い地域の二つ目は空白三つ。旗が負なら何も書かない。
fn zone(out: &mut Vec<u8>, at: Zoned<'_>) {
    match (at.zone, at.tm.summer) {
        (Some(name), _) => out.extend_from_slice(name),
        (None, ..0) => {}
        (None, 0) => out.extend_from_slice(b"UTC"),
        (None, 1..) => out.extend_from_slice(b"   "),
    }
}

/// 下の 32 ビット。週の年は `tm_year` の隣の数。
const fn narrowed(since: i64) -> i32 {
    super::narrow(since)
}

/// `pattern` を当てて `out` に足す。
fn expand(out: &mut Vec<u8>, pattern: &[u8], at: Zoned<'_>) {
    let mut bytes = pattern.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            out.push(byte);
            continue;
        }
        // (`%E` と `%O` の修飾は、C のロケールでは何も変えない)
        while bytes.next_if(|byte| matches!(byte, b'E' | b'O')).is_some() {}
        match bytes.next() {
            Some(conversion) => convert(out, conversion, at),
            None => out.push(b'%'),
        }
    }
}

/// `strftime` の文。終わりの 0 は含まない。
///
/// # 契約
/// - 後: `%` の無い書式はそのまま、`%F %T` は [`super::broken_down`] の欄の年月日と時刻 @test(tests::a_date_is_written_as_its_fields)
#[must_use]
pub fn format(pattern: &[u8], at: Zoned<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    expand(&mut out, pattern, at);
    out
}

#[cfg(test)]
mod tests;
