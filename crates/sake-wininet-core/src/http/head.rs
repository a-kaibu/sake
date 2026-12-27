//! 返事の状態の行とヘッダー。
//!
//! 全て Windows 実機 (guest/httpexchange.golden・guest/httpexchange2.golden) で測った。
//! - 行は LF で終わる (前の CR は除く)。
//! - 状態の行が `HTTP/` (大文字小文字は問わない) で始まらなければ HTTP/0.9 で、状態は 200、版は HTTP/1.0、返事の全てが本文。
//! - 版の後の空白と番号の後の空白は捨て、理由の後ろの空白は残す。生の見出しの 1 行目は `版 番号 理由`。
//! - ヘッダーの行は名前の後ろの空白と値の前後の空白を除く。`:` の無い行、空白で始まる行、名前の空の行は捨てる。
//! - 100 Continue の返事は読み飛ばす。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::Header;

/// 返事の見出し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Head {
    /// 版 (受け取ったまま)。
    pub version: Vec<u8>,
    /// 状態の番号。
    pub status: u16,
    /// 理由。
    pub reason: Vec<u8>,
    /// ヘッダー。
    pub headers: Vec<Header>,
}

/// 読めない返事。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Broken {
    /// 一文字も受け取らずに閉じた (ERROR_HTTP_INVALID_SERVER_RESPONSE)。
    Empty,
    /// チャンクの大きさが読めない (ERROR_INTERNET_INTERNAL_ERROR)。
    Chunk,
    /// 測っていない形。
    Unmeasured,
}

impl Head {
    /// HTTP/0.9 の返事の見出し。
    #[must_use]
    pub fn simple() -> Self {
        Self { version: b"HTTP/1.0".to_vec(), status: 200, reason: b"OK".to_vec(), headers: Vec::new() }
    }

    /// 生の見出し。`end` は行の終わり。
    ///
    /// # 契約
    /// - 後: 状態の行とヘッダーの行に `end` を付けて並べる @test(raw_head_ends_every_line)
    #[must_use]
    pub fn raw(&self, end: &[u8]) -> Vec<u8> {
        let status = self.status.to_string();
        let mut out = [self.version.as_slice(), b" ", status.as_bytes(), b" ", self.reason.as_slice(), end].concat();
        for header in &self.headers {
            out.extend([header.name.as_slice(), b": ", header.value.as_slice(), end].concat());
        }
        out
    }

    /// `name` の最初の値。
    #[must_use]
    pub fn value(&self, name: &[u8]) -> Option<&[u8]> {
        self.headers.iter().find(|header| header.name.eq_ignore_ascii_case(name)).map(|header| header.value.as_slice())
    }
}

/// 前後の空白とタブを除く。
fn trimmed(bytes: &[u8]) -> &[u8] {
    let start = bytes.iter().position(|&byte| !matches!(byte, b' ' | b'\t')).absent(Absent::NotFound, bytes.len());
    let end = bytes.iter().rposition(|&byte| !matches!(byte, b' ' | b'\t')).map(|last| last.saturating_add(1)).absent(Absent::NotFound, start);
    bytes.get(start..end).absent_default(Absent::PastEnd)
}

/// 前の空白を除く。
fn after_spaces(bytes: &[u8]) -> &[u8] {
    let start = bytes.iter().position(|&byte| byte != b' ').absent(Absent::NotFound, bytes.len());
    bytes.get(start..).absent_default(Absent::PastEnd)
}

/// 先頭の語と残り。
fn word(bytes: &[u8]) -> (&[u8], &[u8]) {
    let end = bytes.iter().position(|&byte| byte == b' ').absent(Absent::NotFound, bytes.len());
    bytes.split_at_checked(end).absent_default(Absent::PastEnd)
}

/// 状態の行。
fn status(line: &[u8]) -> Result<Head, Broken> {
    let (version, rest) = word(line);
    let (code, rest) = word(after_spaces(rest));
    if code.len() != 3 || !code.iter().all(u8::is_ascii_digit) {
        return Err(Broken::Unmeasured);
    }
    let status = core::str::from_utf8(code).ok().and_then(|text| text.parse().ok()).ok_or(Broken::Unmeasured)?;
    Ok(Head { version: version.to_vec(), status, reason: after_spaces(rest).to_vec(), headers: Vec::new() })
}

/// ヘッダーの行。捨てる行は `None`。
fn field(line: &[u8]) -> Option<Header> {
    if matches!(line.first(), Some(b' ' | b'\t')) {
        return None;
    }
    let colon = line.iter().position(|&byte| byte == b':')?;
    let (name, rest) = line.split_at_checked(colon)?;
    let name = trimmed(name);
    if name.is_empty() {
        return None;
    }
    Some(Header { name: name.to_vec(), value: trimmed(rest.get(1..).absent_default(Absent::PastEnd)).to_vec() })
}

/// `bytes` の先頭の行 (行の終わりは含まない) と、その後ろの位置。
pub(super) fn next_line(bytes: &[u8]) -> Option<(&[u8], usize)> {
    let end = bytes.iter().position(|&byte| byte == b'\n')?;
    let line = bytes.get(..end)?;
    Some((line.strip_suffix(b"\r").absent(Absent::NotFound, line), end.saturating_add(1)))
}

/// 見出しを読んだ結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Read {
    /// まだ足りない。
    More,
    /// HTTP/0.9。
    Simple,
    /// 見出しと、本文の始まる位置。
    Head(Head, usize),
}

/// `bytes` の先頭の見出し。`closed` は相手が閉じた後。
///
/// # 契約
/// - 後: 100 Continue の返事の後の見出しを返す @test(split_feeding_reads_the_same) @test(measured_responses_read)
pub(super) fn read(bytes: &[u8], closed: bool) -> Result<Read, Broken> {
    let mut at = 0;
    loop {
        let rest = bytes.get(at..).absent_default(Absent::PastEnd);
        let lead = rest.len().min(5);
        if !rest.get(..lead).is_some_and(|lead| b"HTTP/".get(..lead.len()).is_some_and(|prefix| lead.eq_ignore_ascii_case(prefix))) {
            return Ok(Read::Simple);
        }
        if rest.is_empty() && at == 0 && closed {
            return Err(Broken::Empty);
        }
        let Some((line, used)) = next_line(rest) else {
            return if closed { Err(Broken::Unmeasured) } else { Ok(Read::More) };
        };
        let mut head = status(line)?;
        let mut position = at.saturating_add(used);
        loop {
            let Some((line, used)) = next_line(bytes.get(position..).absent_default(Absent::PastEnd)) else {
                return Ok(if closed { Read::Head(head, bytes.len()) } else { Read::More });
            };
            position = position.saturating_add(used);
            if line.is_empty() {
                break;
            }
            head.headers.extend(field(line));
        }
        if head.status != 100 {
            return Ok(Read::Head(head, position));
        }
        at = position;
    }
}
