//! `WWW-Authenticate` の読み取りと方式の選び方。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md の「認証」)。
//! - 一つのヘッダーの初めの語が方式。大文字小文字は区別しない。
//! - 使える Digest があれば Basic より先に選ぶ。知らない方式は飛ばす。知らないアルゴリズムの Digest だけなら、認証を付けずに一度送り直す。
//! - NTLM と Negotiate、`auth` の無い qop の Digest、qop の無い MD5-sess は、利用者と合言葉があるときの送り方を測っていない。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// 方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Method {
    /// Basic。
    Basic,
    /// Digest。
    Digest,
}

/// Digest の問いの値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Params {
    /// nonce。
    pub nonce: Vec<u8>,
    /// opaque。
    pub opaque: Option<Vec<u8>>,
    /// qop に `auth` がある。
    pub qop: bool,
    /// 問いに書かれたアルゴリズム (書かれた字のまま)。
    pub algorithm: Option<Vec<u8>>,
}

impl Params {
    /// MD5-sess。
    #[must_use]
    pub fn session(&self) -> bool {
        self.algorithm.as_ref().is_some_and(|name| name.eq_ignore_ascii_case(b"MD5-sess"))
    }
}

/// 使う問い。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Challenge {
    /// 方式。
    pub method: Method,
    /// realm。
    pub realm: Vec<u8>,
    /// Digest の値。
    pub digest: Option<Params>,
    /// nonce が古いだけで、利用者と合言葉は合っている。
    pub stale: bool,
}

/// 返事の問いから選んだもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// この問いに答える。
    Use(Challenge),
    /// 答えられない Digest だけがある。認証を付けずに一度送り直す。
    Unsupported,
    /// 利用者と合言葉があるときの送り方を測っていない方式がある。
    Unmeasured,
    /// 答えられる問いは無い。
    Nothing,
}

/// 引用符の外の `,` で分ける。
fn pieces(rest: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let (mut start, mut quoted) = (0, false);
    for (at, &byte) in rest.iter().enumerate() {
        if byte == b'"' {
            quoted = !quoted;
        } else if byte == b',' && !quoted {
            out.push(rest.get(start..at).absent_default(Absent::PastEnd));
            start = at.saturating_add(1);
        }
    }
    out.push(rest.get(start..).absent_default(Absent::PastEnd));
    out
}

/// `名前=値` の並びから `name` の値。引用符は外す。
fn parameter(list: &[&[u8]], name: &[u8]) -> Option<Vec<u8>> {
    for piece in list {
        let Some(at) = piece.iter().position(|&byte| byte == b'=') else { continue };
        let Some((key, value)) = piece.split_at_checked(at) else { continue };
        if key.trim_ascii().eq_ignore_ascii_case(name) {
            let value = value.get(1..)?.trim_ascii();
            let inner = value.strip_prefix(b"\"").and_then(|value| value.strip_suffix(b"\""));
            return Some(inner.absent(Absent::Unset, value).to_vec());
        }
    }
    None
}

/// qop の並びに `auth` がある。
fn offers_auth(list: &[u8]) -> bool {
    for item in pieces(list) {
        if item.trim_ascii().eq_ignore_ascii_case(b"auth") {
            return true;
        }
    }
    false
}

/// 一つのヘッダーの問い。
fn read(header: &[u8]) -> Offer {
    let header = header.trim_ascii();
    let end = header.iter().position(u8::is_ascii_whitespace).absent(Absent::NotFound, header.len());
    let (scheme, rest) = header.split_at_checked(end).absent(Absent::PastEnd, (header, &[]));
    let list = pieces(rest);
    let realm = parameter(&list, b"realm").absent_default(Absent::Omitted);
    if scheme.eq_ignore_ascii_case(b"basic") {
        return Offer::Use(Challenge { method: Method::Basic, realm, digest: None, stale: false });
    }
    if scheme.eq_ignore_ascii_case(b"ntlm") || scheme.eq_ignore_ascii_case(b"negotiate") {
        return Offer::Unmeasured;
    }
    if !scheme.eq_ignore_ascii_case(b"digest") {
        return Offer::Nothing;
    }
    let Some(nonce) = parameter(&list, b"nonce") else { return Offer::Nothing };
    let algorithm = parameter(&list, b"algorithm");
    let known = algorithm.as_ref().is_none_or(|name| name.eq_ignore_ascii_case(b"MD5") || name.eq_ignore_ascii_case(b"MD5-sess"));
    if !known {
        return Offer::Unsupported;
    }
    let offered = parameter(&list, b"qop");
    let qop = match &offered {
        Some(list) => offers_auth(list),
        None => false,
    };
    let params = Params { nonce, opaque: parameter(&list, b"opaque"), qop, algorithm };
    if (offered.is_some() || params.session()) && !qop {
        return Offer::Unmeasured;
    }
    let stale = parameter(&list, b"stale").is_some_and(|value| value.eq_ignore_ascii_case(b"true"));
    Offer::Use(Challenge { method: Method::Digest, realm, digest: Some(params), stale })
}

/// 返事の `WWW-Authenticate` の値の並びから選ぶ。
///
/// # 契約
/// - 後: 測っていない方式があれば [`Offer::Unmeasured`]、他は Digest、無ければ Basic の初めのもの @test(digest_is_preferred_over_basic) @test(any_header_reads)
#[must_use]
pub fn choose(headers: &[&[u8]]) -> Offer {
    let mut chosen = Offer::Nothing;
    for &header in headers {
        match (read(header), &chosen) {
            (Offer::Unmeasured, _) => return Offer::Unmeasured,
            (offer @ Offer::Use(_), Offer::Nothing | Offer::Unsupported) => chosen = offer,
            (Offer::Unsupported, Offer::Nothing) => chosen = Offer::Unsupported,
            (Offer::Use(challenge), Offer::Use(held)) if challenge.method == Method::Digest && held.method == Method::Basic => chosen = Offer::Use(challenge),
            _ => {}
        }
    }
    chosen
}
