//! `名前=値; 属性` の読み方。`Set-Cookie` と `InternetSetCookie` は同じ読み方をする。

use super::site::{Site, covers, public};
use sake_num::{Absent, OrAbsent as _};
use super::{Expiry, Setting};
use crate::http::head::trimmed;
use crate::time::{self, Reading};
use sake_kernel32_core::files::dostime::from_fields;

/// 属性を持つ 1 行。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line<'a> {
    /// 名前。
    pub name: &'a [u8],
    /// 値。
    pub value: &'a [u8],
    domain: Option<&'a [u8]>,
    path: Option<&'a [u8]>,
    max_age: Option<i32>,
    expires: Option<&'a [u8]>,
    /// `secure`。
    pub secure: bool,
    /// `httponly`。
    pub http_only: bool,
}

/// 属性が URL の相手に合わず、書かない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rejected;

/// `=` の前と後ろ。
fn halves(piece: &[u8]) -> (&[u8], Option<&[u8]>) {
    match piece.iter().position(|&byte| byte == b'=') {
        Some(at) => (trimmed(piece.get(..at).absent_default(Absent::PastEnd)), Some(trimmed(piece.get(at.saturating_add(1)..).absent_default(Absent::PastEnd)))),
        None => (trimmed(piece), None),
    }
}

/// `max-age` の値。`-` と数だけで 32 ビットに収まるもの。`-0` は読まない。
fn seconds(text: &[u8]) -> Option<i32> {
    let digits = text.strip_prefix(b"-").absent(Absent::NotFound, text);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let value: i32 = core::str::from_utf8(text).ok()?.parse().ok()?;
    if value == 0 && text.starts_with(b"-") { None } else { Some(value) }
}

/// 行を読む。
///
/// # 契約
/// - 後: 最初の `;` の前が名前と値 (`=` が無ければ値)。属性は後のものが勝つ @test(lines_are_read_like_windows)
#[must_use]
pub fn parse(text: &[u8]) -> Line<'_> {
    let mut pieces = text.split(|&byte| byte == b';');
    let (first, second) = halves(pieces.next().absent_default(Absent::Empty));
    let mut line = match second {
        Some(value) => Line { name: first, value, ..Line::default() },
        None => Line { value: first, ..Line::default() },
    };
    for piece in pieces {
        let (key, value) = halves(piece);
        if key.eq_ignore_ascii_case(b"domain") {
            line.domain = value.or(line.domain);
        } else if key.eq_ignore_ascii_case(b"path") {
            line.path = Some(value.absent_default(Absent::Omitted));
        } else if key.eq_ignore_ascii_case(b"secure") {
            line.secure = true;
        } else if key.eq_ignore_ascii_case(b"httponly") {
            line.http_only = true;
        } else if key.eq_ignore_ascii_case(b"max-age") {
            line.max_age = value.and_then(seconds).or(line.max_age);
        } else if key.eq_ignore_ascii_case(b"expires") {
            line.expires = value.filter(|value| !value.is_empty()).or(line.expires);
        }
    }
    line
}

/// 1 秒の FILETIME。
const SECOND: u64 = 10_000_000;

impl Line<'_> {
    /// 今 `now` での期限。`max-age` が `expires` より勝つ。
    fn expiry(&self, now: u64) -> Expiry {
        if let Some(seconds) = self.max_age {
            return match u64::try_from(seconds) {
                Ok(seconds) if seconds > 0 => Expiry::Until(now.saturating_add(seconds.saturating_mul(SECOND))),
                _ => Expiry::Gone,
            };
        }
        let Some(text) = self.expires else { return Expiry::Session };
        let Reading::Read { fields, valid: true } = time::parse(text, now) else { return Expiry::Session };
        match from_fields(&fields.map(u64::from)) {
            Some(time) if time > now => Expiry::Until(time),
            Some(_) => Expiry::Gone,
            None => Expiry::Session,
        }
    }

    /// URL の相手 `site` に書く Cookie。
    ///
    /// # 契約
    /// - 拒む: ホストを含まないか公の接尾辞の `domain`、`/` で始まらない `path` @test(a_setting_stays_inside_its_site)
    pub fn setting(&self, site: &Site, now: u64) -> Result<Setting, Rejected> {
        let domain = match self.domain {
            None => site.host.clone(),
            Some(domain) => {
                let domain = domain.strip_prefix(b".").absent(Absent::NotFound, domain).to_ascii_lowercase();
                if domain.is_empty() || !covers(&domain, &site.host) || public(&domain) {
                    return Err(Rejected);
                }
                domain
            }
        };
        let path = match self.path {
            None => site.path.clone(),
            Some([]) => b"/".to_vec(),
            Some(path) if path.starts_with(b"/") => path.split(|&byte| byte == b'?' || byte == b'#').next().absent_default(Absent::Empty).to_vec(),
            Some(_) => return Err(Rejected),
        };
        Ok(Setting { domain, path, name: self.name.to_vec(), value: self.value.to_vec(), secure: self.secure, http_only: self.http_only, expires: self.expiry(now) })
    }
}
