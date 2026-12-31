//! 新しさ。`Cache-Control` の `no-cache` と `max-age`、次に `Expires`、次に `Last-Modified` で決める。`s-maxage` と `Pragma` は使わない。

use sake_kernel32_core::files::dostime::from_fields;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::http::head::{Head, trimmed};
use crate::time::{self, Reading, fields_of};

/// 1 秒の FILETIME。
const SECOND: u64 = 10_000_000;
/// `max-age=0` と `no-cache` の返事の期限は、受けた時刻のこれだけ前。
const STALE_BY: u64 = 3600 * SECOND;

/// 新しさの決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Life {
    /// `no-cache` か `max-age=0` か読めない `Expires`。いつも古い。
    Never,
    /// `max-age` の秒。`aged` は受けた時にもう経っていた秒。
    Seconds {
        /// `max-age`。
        most: u64,
        /// `Age` と、`Date` から経った秒の大きい方。
        aged: u64,
    },
    /// `Expires` の時刻 (FILETIME)。
    At(u64),
    /// `Last-Modified` だけ。受けた時刻からこの長さ (FILETIME) は新しい。
    Heuristic(u64),
    /// どれも無い。受けたプロセスの間だけ新しい。
    Session,
}

/// 日時の文字列の FILETIME。
fn instant(text: &[u8], now: u64) -> Option<u64> {
    match time::parse(text, now) {
        Reading::Read { fields, valid: true } => from_fields(&fields.map(u64::from)),
        Reading::Read { .. } | Reading::Unknown => None,
    }
}

/// `Cache-Control` の指定。
pub(super) fn directives(head: &Head) -> Vec<Vec<u8>> {
    let mut directives = Vec::new();
    for header in &head.headers {
        if !header.name.eq_ignore_ascii_case(b"cache-control") {
            continue;
        }
        for directive in header.value.split(|&byte| byte == b',') {
            directives.push(trimmed(directive).to_ascii_lowercase());
        }
    }
    directives
}

/// 数だけの値。大きすぎる数は一番大きい数。
fn number(text: &[u8]) -> Option<u64> {
    if text.is_empty() || !text.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut value = 0u64;
    for &digit in text {
        value = value.saturating_mul(10).saturating_add(u64::from(digit.wrapping_sub(b'0')));
    }
    Some(value)
}

/// 返事 `head` を時刻 `now` に受けたときの決め方。何も言っていなければ `None`。
fn stated(head: &Head, now: u64) -> Option<Life> {
    let mut most = None;
    for directive in directives(head) {
        if directive == b"no-cache" {
            return Some(Life::Never);
        }
        if let Some(seconds) = directive.strip_prefix(b"max-age=".as_slice()).and_then(number) {
            most = Some(seconds);
        }
    }
    if let Some(most) = most {
        if most == 0 {
            return Some(Life::Never);
        }
        let dated = head.value(b"date").and_then(|date| instant(date, now)).map(|date| now.saturating_sub(date) / SECOND);
        let age = head.value(b"age").and_then(number);
        let aged = age.absent(Absent::Omitted, 0).max(dated.absent(Absent::Omitted, 0));
        return Some(Life::Seconds { most, aged });
    }
    head.value(b"expires").map(|text| match instant(text, now) {
        Some(time) => Life::At(time),
        None => Life::Never,
    })
}

impl Life {
    /// 返事 `head` を時刻 `now` に受けたときの決め方。
    ///
    /// # 契約
    /// - 後: `no-cache` は `max-age` に勝ち、`max-age` は `Expires` に勝ち、`Expires` は `Last-Modified` に勝つ @test(the_strongest_statement_wins)
    #[must_use]
    pub fn of(head: &Head, now: u64) -> Self {
        if let Some(life) = stated(head, now) {
            return life;
        }
        let Some(modified) = head.value(b"last-modified").and_then(|text| instant(text, now)) else { return Self::Session };
        let dated = head.value(b"date").and_then(|date| instant(date, now)).absent(Absent::Omitted, now);
        // 更新してから経った時間の 1 割
        Self::Heuristic(dated.saturating_sub(modified) / 10)
    }

    /// 304 の返事 `head` を受けた後の決め方。304 が何も言わなければ前のままで、前の返事の古さは引かない。
    ///
    /// # 契約
    /// - 後: 期限を言わない 304 は決め方を変えない @test(a_not_modified_answer_keeps_the_body)
    #[must_use]
    pub fn renewed(self, head: &Head, now: u64) -> Self {
        let unchanged = match self {
            Self::Seconds { most, .. } => Self::Seconds { most, aged: 0 },
            other @ (Self::Never | Self::At(_) | Self::Heuristic(_) | Self::Session) => other,
        };
        stated(head, now).absent(Absent::Omitted, unchanged)
    }

    /// 時刻 `checked` に受けた返事の期限。期限を持たなければ `None`。
    ///
    /// # 契約
    /// - 後: `Never` は受けた時刻より前 @test(an_entry_is_served_only_while_fresh)
    #[must_use]
    pub const fn expiry(self, checked: u64) -> Option<u64> {
        match self {
            Self::Never => Some(checked.saturating_sub(STALE_BY)),
            Self::Seconds { most, aged } => Some(checked.saturating_add(most.saturating_sub(aged).saturating_mul(SECOND))),
            Self::At(time) => Some(time),
            Self::Heuristic(_) | Self::Session => None,
        }
    }
}

/// FILETIME を `Sun, 06 Nov 1994 08:49:37 GMT` の形にする。
///
/// # 契約
/// - 後: 読み返すと秒までの同じ時刻 @test(a_stamp_reads_back)
#[must_use]
pub fn stamp(time: u64) -> Vec<u8> {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let [year, month, weekday, day, hour, minute, second, _] = fields_of(time);
    let weekday = DAYS.get(usize::from(weekday)).absent(Absent::PastEnd, &"Sun");
    let month = MONTHS.get(usize::from(month.saturating_sub(1))).absent(Absent::PastEnd, &"Jan");
    format!("{weekday}, {day:02} {month} {year} {hour:02}:{minute:02}:{second:02} GMT").into_bytes()
}
