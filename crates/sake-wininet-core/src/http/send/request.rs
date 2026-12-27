//! `HttpSendRequest` の要求の組み立てと、受け取った見出しの扱い。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::super::compose::{Composed, compose};
use super::super::headers::{ADD_IF_NEW, add_lines};
use super::super::strings::{Kind, read, read_counted};
use super::super::transfer::Journey;
use super::super::{Entry, Node, case};
use super::{Endpoint, Sending};
use crate::WininetCase;

/// INTERNET_FLAG_RELOAD。
const RELOAD: u32 = 0x8000_0000;
/// INTERNET_FLAG_NO_CACHE_WRITE。
const NO_CACHE_WRITE: u32 = 0x0400_0000;
/// INTERNET_FLAG_KEEP_CONNECTION。
const KEEP_CONNECTION: u32 = 0x0040_0000;
/// INTERNET_FLAG_NO_COOKIES。
const NO_COOKIES: u32 = 0x0008_0000;
/// INTERNET_FLAG_NO_AUTO_REDIRECT。
const NO_AUTO_REDIRECT: u32 = 0x0020_0000;
/// 長さを渡さない (0 で終わる文字列)。
const UNTERMINATED: u32 = u32::MAX;
/// 本文の長さの上限。
const LONGEST_BODY: u32 = 0x0100_0000;

/// 相手の番地。IPv4 の番地の文字列か `localhost` だけを引ける。
fn address(host: &[u8]) -> Option<[u8; 4]> {
    if host.eq_ignore_ascii_case(b"localhost") {
        return Some([127, 0, 0, 1]);
    }
    let text = core::str::from_utf8(host).ok()?;
    let address: core::net::Ipv4Addr = text.parse().ok()?;
    Some(address.octets())
}

/// 本文のバイト。
fn body_of(state: &mut Sending<'_>, body: Va, length: u32) -> Result<Vec<u8>, Halt> {
    if body.get() == 0 || length == 0 {
        return Ok(Vec::new());
    }
    if length > LONGEST_BODY {
        return Err(case(WininetCase::LongText));
    }
    let mut bytes = vec![0; sake_num::host_len(length)];
    state.wire.guest.read_into(body, &mut bytes)?;
    Ok(bytes)
}

/// 要求を組み立てて送り始める。断るなら最後のエラー。
///
/// # 契約
/// - 拒む: HTTPS、番地でない相手、キャッシュから返る要求、書けないヘッダーは `Refused`
/// - 後: 接続を始めて、要求の側の送った見出しを覚える @test(a_request_is_sent_and_read)
pub(super) fn begin(state: &mut Sending<'_>, (request, headers, headers_length, body, body_length): (Number, Va, Number, Va, Number)) -> Result<Option<WinError>, Halt> {
    let (connection, node_headers, verb, path, secure, flags) = match state.wire.handles.get(request.0) {
        None => return Ok(Some(WinError::INVALID_HANDLE)),
        Some(Entry { parent, node: Node::Request { headers, verb, path, secure, flags, .. }, .. }) => (*parent, headers.clone(), verb.clone(), path.clone(), *secure, *flags),
        Some(_) => return Ok(Some(WinError::code::<12018>())),
    };
    if secure {
        return Err(case(WininetCase::SecureRequest));
    }
    let timeouts = state.wire.handles.get(request.0).map(|entry| entry.timeouts).ok_or_else(|| case(WininetCase::UnmeasuredSend))?;
    let (session, host, port) = match state.wire.handles.get(connection) {
        Some(Entry { parent, node: Node::Connect { host, port, user, password }, .. }) if user.is_empty() && password.is_empty() => (*parent, host.clone(), *port),
        _ => return Err(case(WininetCase::UnmeasuredSend)),
    };
    let agent = match state.wire.handles.get(session) {
        Some(Entry { node: Node::Internet { asynchronous: true, .. }, .. }) => return Err(case(WininetCase::AsynchronousSession)),
        Some(Entry { node: Node::Internet { agent, .. }, .. }) => agent.clone(),
        _ => return Err(case(WininetCase::UnmeasuredSend)),
    };
    let mut all = node_headers;
    if headers.get() != 0 && headers_length.0 != 0 {
        let lines = match headers_length.0 {
            UNTERMINATED => read(&mut state.wire.guest, headers, Kind::Ansi)?.absent_default(Absent::Omitted),
            count => read_counted(&mut state.wire.guest, headers, sake_num::host_len(count), Kind::Ansi)?,
        };
        add_lines(&mut all, &lines, ADD_IF_NEW).map_err(|_| case(WininetCase::UnmeasuredSend))?;
    }
    let body = body_of(state, body, body_length.0)?;
    let target = Endpoint { address: address(&host).ok_or_else(|| case(WininetCase::HostByName))?, port };
    let composed = Composed {
        verb: &verb, path: &path, headers: &all, agent: &agent, host: &host, port, body: &body,
        keep_connection: flags & KEEP_CONNECTION != 0, reload: flags & RELOAD != 0,
    };
    let bytes = compose(&composed).map_err(|_| case(WininetCase::UnmeasuredSend))?;
    let url = [host.as_slice(), b":", port.to_string().as_bytes(), &path].concat();
    if flags & RELOAD == 0 && state.exchanges.cached(&url) {
        return Err(case(WininetCase::CachedResponse));
    }
    if flags & NO_CACHE_WRITE == 0 && verb == b"GET" {
        state.exchanges.cache(url);
    }
    let head_length = bytes.len().saturating_sub(body.len());
    let journey = Journey { session, target, headless: verb.eq_ignore_ascii_case(b"HEAD"), bytes: bytes.clone(), timeouts };
    if !state.exchanges.start(&mut state.line, request.0, journey) {
        return Err(case(WininetCase::HandlesRunOut));
    }
    if let Some(Entry { node: Node::Request { sent, response, headers: held, .. }, .. }) = state.wire.handles.get_mut(request.0) {
        *sent = bytes.get(..head_length).map(<[u8]>::to_vec);
        *response = None;
        *held = all;
    }
    Ok(None)
}

/// 受け取った見出しを要求に覚える。
///
/// # 契約
/// - 拒む: Cookie を覚える返事と、たどる先のある返事は `Refused`
pub(super) fn received(state: &mut Sending<'_>, request: u32) -> Result<(), Halt> {
    let head = state.exchanges.flight(request).and_then(|flight| flight.response.head().cloned()).ok_or_else(|| case(WininetCase::UnmeasuredSend))?;
    let Some(Entry { node: Node::Request { response, flags, .. }, .. }) = state.wire.handles.get_mut(request) else { return Err(case(WininetCase::UnmeasuredSend)) };
    if head.value(b"set-cookie").is_some() && *flags & NO_COOKIES == 0 {
        return Err(case(WininetCase::Cookies));
    }
    if matches!(head.status, 301 | 302 | 303 | 307 | 308) && head.value(b"location").is_some() && *flags & NO_AUTO_REDIRECT == 0 {
        return Err(case(WininetCase::Redirects));
    }
    if matches!(head.status, 401 | 407) {
        return Err(case(WininetCase::Authentication));
    }
    *response = Some(head);
    Ok(())
}
