//! 送る要求のバイト。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md)。
//! - 要求の行は `方法 道 HTTP/1.1`。道が `/` で始まらなければ付け、空白は `%20` にする。
//! - 呼んだ側のヘッダーを足した順に並べ、後ろに `User-Agent` (名乗りが空でなく、呼んだ側に無ければ)、`Host` (呼んだ側に無ければ。ポート 80 は
//!   付けない)、`Content-Length` (本文があるか、方法が GET でも HEAD でもなければ)、`Connection: Keep-Alive` (INTERNET_FLAG_KEEP_CONNECTION)、
//!   `Cache-Control: no-cache` (INTERNET_FLAG_RELOAD) の順に足す。
//! - GET でない要求には、INTERNET_FLAG_RELOAD が無くても `Cache-Control: no-cache` を付ける。
//! - 覚えた返事を確かめる条件 (`If-Modified-Since`・`If-None-Match`) は Cookie の前に付ける。
//! - 呼んだ側の `Connection: close` は `Connection: Close` にする。
//! - リダイレクトでたどる要求は `Connection: Keep-Alive` を最後に足し、相手が変われば `Host` をその前に回す。
//! - 同じ要求のハンドルで送り直す要求も、INTERNET_FLAG_KEEP_CONNECTION が無ければ `Connection: Keep-Alive` を最後に足す。
//! - 形の既定のポート (80 か 443) は `Host` に書かない。
//! - INTERNET_FLAG_NO_COOKIES が無ければ呼んだ側の `Cookie` は送らず、保管庫の Cookie を全てのヘッダーの後ろに付ける。
//! - 認証の `Authorization` は Cookie の後ろに付ける。

use super::Header;
use super::redirect::default_port;

/// 送る要求の材料。
#[derive(Clone, Copy, Debug)]
pub struct Composed<'a> {
    /// 方法。
    pub verb: &'a [u8],
    /// 道。
    pub path: &'a [u8],
    /// 呼んだ側のヘッダー。
    pub headers: &'a [Header],
    /// InternetOpen の名乗り。
    pub agent: &'a [u8],
    /// 相手の名前。
    pub host: &'a [u8],
    /// 相手のポート。
    pub port: u16,
    /// 本文。
    pub body: &'a [u8],
    /// INTERNET_FLAG_KEEP_CONNECTION。
    pub keep_connection: bool,
    /// INTERNET_FLAG_RELOAD。
    pub reload: bool,
    /// 何本目の要求か。
    pub leg: Leg,
    /// TLS の要求。
    pub secure: bool,
    /// 同じ要求のハンドルで前に送った。
    pub resent: bool,
    /// Cookie の付け方。
    pub cookies: Cookies<'a>,
    /// こちらで付ける `Authorization` の値。あれば呼んだ側の `Authorization` は送らない。
    pub authorization: Option<&'a [u8]>,
    /// 覚えた返事を確かめる条件のヘッダー。
    pub conditions: &'a [Header],
}

/// `Cookie` ヘッダーの付け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cookies<'a> {
    /// 呼んだ側のヘッダーのまま (INTERNET_FLAG_NO_COOKIES)。
    Caller,
    /// 呼んだ側の `Cookie` を捨て、保管庫のものを最後に付ける。
    Jar(Option<&'a [u8]>),
}

/// 何本目の要求か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    /// 呼んだ側の要求。
    First,
    /// リダイレクトでたどる要求。相手が変わると `Host` は後ろに回る。
    Followed {
        /// 相手の名前かポートが変わった。
        host_moved: bool,
    },
}

/// 測っていない要求の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

/// 道に書けるバイト (測ったのは空白と、そのまま送る印字できる文字と ASCII の外のバイト)。
const fn plain(byte: u8) -> bool {
    matches!(byte, b'!'..=b'~' | 0x80..) && !matches!(byte, b'"' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'{' | b'|' | b'}')
}

/// 道のバイト。
pub(super) fn path_bytes(path: &[u8]) -> Result<Vec<u8>, Unmeasured> {
    let mut out = Vec::new();
    if !path.starts_with(b"/") {
        out.push(b'/');
    }
    for &byte in path {
        match byte {
            b' ' => out.extend_from_slice(b"%20"),
            byte if plain(byte) => out.push(byte),
            _ => return Err(Unmeasured),
        }
    }
    Ok(out)
}

/// 行 `名前: 値` を足す。
fn line(out: &mut Vec<u8>, name: &[u8], value: &[u8]) {
    out.extend([name, b": ", value, b"\r\n"].concat());
}

/// 送るバイト (本文まで)。
///
/// # 契約
/// - 拒む: 測っていない道の文字、`Connection` の値、GET と HEAD の小文字の方法は [`Unmeasured`]
/// - 後: 要求の行、ヘッダー、空の行、本文 @test(composed_requests_end_with_the_body) @test(measured_requests_compose)
pub fn compose(request: &Composed<'_>) -> Result<Vec<u8>, Unmeasured> {
    let mut out = [request.verb, b" ", path_bytes(request.path)?.as_slice(), b" HTTP/1.1\r\n"].concat();
    let mut agent = false;
    let mut host = false;
    let sent = request.headers.iter().filter(|header| {
        let replaced = request.authorization.is_some() && header.name.eq_ignore_ascii_case(b"authorization");
        !replaced && (request.cookies == Cookies::Caller || !header.name.eq_ignore_ascii_case(b"cookie"))
    });
    for header in sent {
        agent = agent || header.name.eq_ignore_ascii_case(b"user-agent");
        host = host || header.name.eq_ignore_ascii_case(b"host");
        if header.name.eq_ignore_ascii_case(b"content-length") {
            return Err(Unmeasured);
        }
        if header.name.eq_ignore_ascii_case(b"connection") {
            if !header.value.eq_ignore_ascii_case(b"close") {
                return Err(Unmeasured);
            }
            line(&mut out, &header.name, b"Close");
        } else {
            line(&mut out, &header.name, &header.value);
        }
    }
    if !agent && !request.agent.is_empty() {
        line(&mut out, b"User-Agent", request.agent);
    }
    let followed = matches!(request.leg, Leg::Followed { .. });
    // たどる要求の Host・Connection: close・KEEP_CONNECTION・本文は測っていない
    if followed && (host || request.keep_connection || !request.body.is_empty() || request.headers.iter().any(|header| header.name.eq_ignore_ascii_case(b"connection"))) {
        return Err(Unmeasured);
    }
    let moved = request.leg == Leg::Followed { host_moved: true };
    let port = if request.port == default_port(request.secure) { String::new() } else { format!(":{}", request.port) };
    let name = [request.host, port.as_bytes()].concat();
    if !host && !moved {
        line(&mut out, b"Host", &name);
    }
    let get = request.verb.eq_ignore_ascii_case(b"GET") || request.verb.eq_ignore_ascii_case(b"HEAD");
    if get && request.verb != b"GET" && request.verb != b"HEAD" {
        return Err(Unmeasured);
    }
    if !request.body.is_empty() || !get {
        line(&mut out, b"Content-Length", request.body.len().to_string().as_bytes());
    }
    if request.keep_connection {
        line(&mut out, b"Connection", b"Keep-Alive");
    }
    if request.reload || request.verb != b"GET" {
        line(&mut out, b"Cache-Control", b"no-cache");
    }
    if moved {
        line(&mut out, b"Host", &name);
    }
    let closes = request.headers.iter().any(|header| header.name.eq_ignore_ascii_case(b"connection"));
    if followed || (request.resent && !request.keep_connection && !closes) {
        line(&mut out, b"Connection", b"Keep-Alive");
    }
    for condition in request.conditions {
        line(&mut out, &condition.name, &condition.value);
    }
    if let Cookies::Jar(Some(value)) = request.cookies
        && !value.is_empty()
    {
        line(&mut out, b"Cookie", value);
    }
    if let Some(value) = request.authorization {
        line(&mut out, b"Authorization", value);
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(request.body);
    Ok(out)
}
