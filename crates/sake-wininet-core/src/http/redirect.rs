//! 返事の `Location` のたどり方。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md)。
//! - 300・301・302・303・307・308 で `Location` があれば、GET と HEAD はそのまま、POST の 300・301・302 と全ての 303 (HEAD も) は GET
//!   でたどる。他は ERROR_HTTP_REDIRECT_NEEDS_CONFIRMATION。
//! - `Location` が無ければ ERROR_HTTP_HEADER_NOT_FOUND。10 回を超えてたどると ERROR_HTTP_REDIRECT_FAILED。
//! - 相対の道は今の道の問い合わせを除いた場所から解き、空は `/`、`?` で始まれば今の道に付け、`#` から後ろは捨てる。
//! - `http:` と `https:` でない形と相手の名前が空の形は、たどらずにそのまま返事にする。ポートが 65535 を超えれば ERROR_INTERNET_INVALID_URL。
//! - `http:` と `https:` の間も確かめ無しにたどる。相対の形は今の形を保つ。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::url::resolved;

/// たどる回数の上限。
pub const MOST_HOPS: u32 = 10;

/// 形ごとの既定のポート。
#[must_use]
pub const fn default_port(secure: bool) -> u16 {
    if secure { 443 } else { 80 }
}

/// 相手。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Server {
    /// 相手の名前。
    pub host: Vec<u8>,
    /// 相手のポート。
    pub port: u16,
}

/// 行き先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// 相手。
    pub server: Server,
    /// 道 (問い合わせを含む)。
    pub path: Vec<u8>,
    /// `https:` の行き先。
    pub secure: bool,
}

/// `Location` を解いた結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// たどる。
    Move(Place),
    /// たどらずに返事にする。
    Stay,
}

/// たどれない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    /// ポートが 65535 を超える。
    Port,
    /// 測っていない形。
    Unmeasured,
}

/// `status` が行き先を持つ返事の番号。
#[must_use]
pub const fn moving(status: u16) -> bool {
    matches!(status, 300..=303 | 307 | 308)
}

/// 方法 `verb` の要求が `status` の返事をたどるときの方法。`Ok(None)` はたどらない (確かめが要る)。
///
/// # Errors
///
/// 大文字でない GET・HEAD・POST。
pub fn followed(status: u16, verb: &[u8]) -> Result<Option<Vec<u8>>, Reject> {
    let known: [&[u8]; 3] = [b"GET", b"HEAD", b"POST"];
    if known.iter().any(|name| verb.eq_ignore_ascii_case(name) && verb != *name) {
        return Err(Reject::Unmeasured);
    }
    let get = verb == b"GET" || verb == b"HEAD";
    Ok(match status {
        303 => Some(b"GET".to_vec()),
        _ if get => Some(verb.to_vec()),
        300..=302 if verb == b"POST" => Some(b"GET".to_vec()),
        _ => None,
    })
}

/// 相手の名前とポートの形 `名前[:ポート]`。
fn authority(text: &[u8], secure: bool) -> Result<Option<Server>, Reject> {
    if text.contains(&b'@') || text.iter().any(u8::is_ascii_uppercase) {
        return Err(Reject::Unmeasured);
    }
    let (host, port) = match text.iter().position(|&byte| byte == b':') {
        None => (text, default_port(secure)),
        Some(at) => {
            let (host, rest) = text.split_at_checked(at).ok_or(Reject::Unmeasured)?;
            let digits = rest.get(1..).ok_or(Reject::Unmeasured)?;
            if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
                return Err(Reject::Unmeasured);
            }
            let port = core::str::from_utf8(digits).ok().and_then(|digits| digits.parse::<u32>().ok()).ok_or(Reject::Port)?;
            (host, u16::try_from(port).map_err(|_| Reject::Port)?)
        }
    };
    Ok((!host.is_empty()).then(|| Server { host: host.to_vec(), port }))
}

/// 道の `.` と `..` を解く。`?` から後ろは変えない。
fn dotless(path: &[u8]) -> Result<Vec<u8>, Reject> {
    let cut = path.iter().position(|&byte| byte == b'?').absent(Absent::NotFound, path.len());
    let (before, after) = path.split_at_checked(cut).ok_or(Reject::Unmeasured)?;
    if after.windows(2).any(|pair| pair == b"/.") {
        return Err(Reject::Unmeasured);
    }
    let mut out = resolved(before).map_err(|_| Reject::Unmeasured)?;
    out.extend_from_slice(after);
    Ok(out)
}

/// 絶対の形の `//名前[:ポート][道]`。
fn absolute(text: &[u8], secure: bool) -> Result<Target, Reject> {
    let end = text.iter().position(|&byte| matches!(byte, b'/' | b'?')).absent(Absent::NotFound, text.len());
    let (name, path) = text.split_at_checked(end).ok_or(Reject::Unmeasured)?;
    let Some(server) = authority(name, secure)? else { return Ok(Target::Stay) };
    if path.first() == Some(&b'?') {
        return Err(Reject::Unmeasured);
    }
    let path = if path.is_empty() { b"/".to_vec() } else { dotless(path)? };
    Ok(Target::Move(Place { server, path, secure }))
}

/// 今の行き先 `base` で、返事の `Location` を解く。
///
/// # Errors
///
/// たどれないポート、測っていない形。
///
/// # 契約
/// - 後: 道は `/` で始まり、`#` を含まない @test(locations_resolve_inside_the_base)
pub fn resolve(base: &Place, location: &[u8]) -> Result<Target, Reject> {
    if location.iter().any(|&byte| matches!(byte, b'\\' | b'\t' | b'\r' | b'\n')) {
        return Err(Reject::Unmeasured);
    }
    let cut = location.iter().position(|&byte| byte == b'#').absent(Absent::NotFound, location.len());
    let text = location.get(..cut).ok_or(Reject::Unmeasured)?;
    if text.is_empty() && !location.is_empty() {
        return Err(Reject::Unmeasured);
    }
    let scheme = text.iter().position(|&byte| matches!(byte, b':' | b'/' | b'?'));
    if let Some(at) = scheme
        && text.get(at) == Some(&b':')
    {
        let (name, rest) = text.split_at_checked(at).ok_or(Reject::Unmeasured)?;
        let rest = rest.get(1..).ok_or(Reject::Unmeasured)?;
        let secure = name.eq_ignore_ascii_case(b"https");
        if name.eq_ignore_ascii_case(b"ftp") {
            return Ok(Target::Stay);
        }
        if !secure && !name.eq_ignore_ascii_case(b"http") {
            return Err(Reject::Unmeasured);
        }
        return absolute(rest.strip_prefix(b"//").ok_or(Reject::Unmeasured)?, secure);
    }
    if let Some(rest) = text.strip_prefix(b"//") {
        return absolute(rest, base.secure);
    }
    let query = base.path.iter().position(|&byte| byte == b'?').absent(Absent::NotFound, base.path.len());
    let bare = base.path.get(..query).ok_or(Reject::Unmeasured)?;
    let path = match text.first() {
        None => b"/".to_vec(),
        Some(b'/') => dotless(text)?,
        Some(b'?') => [bare, text].concat(),
        Some(_) => {
            let folder = match bare.iter().rposition(|&byte| byte == b'/') {
                Some(at) => bare.get(..at.saturating_add(1)).ok_or(Reject::Unmeasured)?,
                None => b"/",
            };
            dotless(&[folder, text].concat())?
        }
    };
    Ok(Target::Move(Place { server: base.server.clone(), path, secure: base.secure }))
}
