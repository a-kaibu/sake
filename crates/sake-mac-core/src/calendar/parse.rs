//! `strptime` の読み取り (C のロケール、協定世界時。FreeBSD の変換を macOS で測って直した形。値は kikizake の組 dynamic)。

use super::Tm;

mod complete;
mod convert;
mod scan;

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
