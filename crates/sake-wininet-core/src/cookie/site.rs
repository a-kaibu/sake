//! Cookie の URL とドメイン。

use sake_num::{Absent, OrAbsent as _};

/// 送受信の相手と道。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    /// ホスト (小文字)。
    pub host: Vec<u8>,
    /// 道のディレクトリ (終わりの `/` を含む)。
    pub path: Vec<u8>,
    /// https。
    pub secure: bool,
}

/// Cookie を扱えない URL。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// ERROR_INTERNET_INVALID_URL (12005)。
    Invalid,
    /// ERROR_INTERNET_UNRECOGNIZED_SCHEME (12006)。
    Unrecognized,
    /// ERROR_INVALID_PARAMETER (87)。
    Scheme,
    /// `file:` (書けるが読めない)。
    File,
}

/// 道のディレクトリ。`?` と `#` から先は除き、最後の `/` まで。
///
/// # 契約
/// - 後: `/` で始まり `/` で終わる @test(a_directory_ends_with_a_slash)
#[must_use]
pub fn directory(path: &[u8]) -> Vec<u8> {
    let end = path.iter().position(|&byte| byte == b'?' || byte == b'#').absent(Absent::NotFound, path.len());
    let whole = path.get(..end).absent_default(Absent::PastEnd);
    match whole.iter().rposition(|&byte| byte == b'/') {
        Some(last) if whole.starts_with(b"/") => whole.get(..last.saturating_add(1)).absent_default(Absent::PastEnd).to_vec(),
        _ => b"/".to_vec(),
    }
}

/// URL を分ける。
///
/// # 契約
/// - 拒む: スキームが無い、ホストが無い、ホストに `\`、http と https 以外のスキーム @test(urls_are_split_for_cookies)
pub fn site(url: &[u8]) -> Result<Site, Refusal> {
    let colon = url.iter().position(|&byte| byte == b':').ok_or(Refusal::Unrecognized)?;
    let (scheme, rest) = url.split_at_checked(colon).ok_or(Refusal::Unrecognized)?;
    let secure = scheme.eq_ignore_ascii_case(b"https");
    if scheme.eq_ignore_ascii_case(b"file") {
        return Err(Refusal::File);
    }
    if !secure && !scheme.eq_ignore_ascii_case(b"http") {
        return Err(Refusal::Scheme);
    }
    let rest = rest.strip_prefix(b"://").ok_or(Refusal::Unrecognized)?;
    let end = rest.iter().position(|&byte| matches!(byte, b'/' | b'?' | b'#')).absent(Absent::NotFound, rest.len());
    let (authority, path) = rest.split_at_checked(end).ok_or(Refusal::Unrecognized)?;
    if authority.contains(&b'\\') {
        return Err(Refusal::Invalid);
    }
    let server = authority.rsplit(|&byte| byte == b'@').next().absent_default(Absent::Empty);
    let host = server.split(|&byte| byte == b':').next().absent_default(Absent::Empty);
    if host.is_empty() {
        return Err(Refusal::Unrecognized);
    }
    Ok(Site { host: host.to_ascii_lowercase(), path: directory(path), secure })
}

/// `host` が IPv4 の番地の書き方。
fn numeric(host: &[u8]) -> bool {
    core::str::from_utf8(host).is_ok_and(|text| text.parse::<core::net::Ipv4Addr>().is_ok())
}

/// ドメイン `domain` の Cookie が `host` に届く。番地の下のドメインは無い。
///
/// # 契約
/// - 後: 同じか、番地でない `host` が `.domain` で終わる @test(a_domain_covers_its_subdomains)
#[must_use]
pub fn covers(domain: &[u8], host: &[u8]) -> bool {
    if domain == host {
        return true;
    }
    let below = host.strip_suffix(domain).is_some_and(|front| front.ends_with(b"."));
    below && !numeric(host)
}

/// `domain` 全体が公の接尾辞 (誰でも下の名前を取れる)。下の名前が全て接尾辞になる名前 (`*.kobe.jp` の `kobe.jp`) も含める。
///
/// # 契約
/// - 後: Public Suffix List の接尾辞そのものか、その下の任意の名前が接尾辞 @test(public_suffixes_are_recognized)
#[must_use]
pub fn public(domain: &[u8]) -> bool {
    !numeric(domain) && (whole(domain) || whole(&[b"no-such-label.", domain].concat()))
}

/// Public Suffix List の規則。一行に一つで、`*.` はその下の一段の全て、`!` は例外。
pub(super) const RULES: &str = include_str!("../../psl/rules.txt");

/// `name` の全体が一覧の接尾辞。一段の名前は、一覧に無くても接尾辞。末尾の `.` は見ない。
fn whole(name: &[u8]) -> bool {
    let bare = name.strip_suffix(b".").absent(Absent::Omitted, name);
    let Some(dot) = bare.iter().position(|&byte| byte == b'.') else {
        return !name.is_empty();
    };
    let name = bare;
    let parent = name.split_at_checked(dot).and_then(|(_, rest)| rest.strip_prefix(b"."));
    let mut listed = false;
    for rule in RULES.lines().map(str::as_bytes) {
        if rule.strip_prefix(b"!") == Some(name) {
            return false;
        }
        listed |= rule == name || (parent.is_some() && rule.strip_prefix(b"*.") == parent);
    }
    listed
}
