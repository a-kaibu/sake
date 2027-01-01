//! `HttpQueryInfo`。送る前は、応答の側には版と状態の番号と空の生の見出ししか無い。

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::head::Head;
use super::strings::{Output, deliver, deliver_word, put, read, shaped, word};
use super::{Entry, FALSE, Header, Hinternet, Node, Wire, case, done, refuse};
use crate::WininetCase;

/// HTTP_QUERY_FLAG_REQUEST_HEADERS。
const REQUEST_SIDE: u32 = 0x8000_0000;
/// HTTP_QUERY_FLAG_NUMBER。
const NUMBER: u32 = 0x2000_0000;
/// HTTP_QUERY_VERSION。
const VERSION: u32 = 18;
/// HTTP_QUERY_STATUS_CODE。
const STATUS_CODE: u32 = 19;
/// HTTP_QUERY_STATUS_TEXT。
const STATUS_TEXT: u32 = 20;
/// HTTP_QUERY_RAW_HEADERS。
const RAW: u32 = 21;
/// HTTP_QUERY_RAW_HEADERS_CRLF。
const RAW_CRLF: u32 = 22;
/// HTTP_QUERY_REQUEST_METHOD。
const METHOD: u32 = 45;
/// HTTP_QUERY_CUSTOM。
const CUSTOM: u32 = 0xffff;
/// 知らない種類の始まり (この値は ERROR_INVALID_PARAMETER と測った)。
const UNKNOWN: u32 = 200;

/// HTTP_QUERY_* の番号ごとのヘッダーの名前 (空はヘッダーの名前でない)。
const NAMES: [&str; 70] = [
    "mime-version", "content-type", "content-transfer-encoding", "content-id", "content-description",
    "content-length", "content-language", "allow", "public", "date", "expires", "last-modified",
    "message-id", "uri", "derived-from", "cost", "link", "pragma", "", "", "", "", "", "connection",
    "accept", "accept-charset", "accept-encoding", "accept-language", "authorization", "content-encoding",
    "forwarded", "from", "if-modified-since", "location", "", "referer", "retry-after", "server",
    "title", "user-agent", "www-authenticate", "proxy-authenticate", "accept-ranges", "set-cookie",
    "cookie", "", "refresh", "content-disposition", "age", "cache-control", "content-base",
    "content-location", "content-md5", "content-range", "etag", "host", "if-match", "if-none-match",
    "if-range", "if-unmodified-since", "max-forwards", "proxy-authorization", "range",
    "transfer-encoding", "upgrade", "vary", "via", "warning", "expect", "proxy-connection",
];

/// 問い合わせの関数が借りる状態。
pub struct Asking<'a> {
    /// ハンドルとメモリ。
    pub wire: Wire<'a>,
    /// W の答えに使う ANSI のコードページ。
    pub code_page: CodePage,
}

/// 要求の側の生の見出し。`end` は行の終わり。
///
/// # 契約
/// - 後: 要求の行と、ヘッダーごとの `名前: 値` の行に `end` を付けて並べる @test(raw_headers_end_every_line)
#[must_use]
pub fn raw(verb: &[u8], path: &[u8], headers: &[Header], end: &[u8]) -> Vec<u8> {
    let mut out = [verb, b" ", path, b" HTTP/1.1", end].concat();
    for header in headers {
        out.extend([header.name.as_slice(), b": ", header.value.as_slice(), end].concat());
    }
    out
}

/// 値を、書く中身と、位置を進めるかにする。
struct Found {
    value: Vec<u8>,
    header: bool,
}

/// 名前 `name` の `index` 番目 (0 始まり) のヘッダーの値。
fn nth_named(headers: &[Header], name: &[u8], index: u32) -> Option<Vec<u8>> {
    let mut before = index;
    for header in headers {
        if header.name.eq_ignore_ascii_case(name) {
            let Some(rest) = before.checked_sub(1) else { return Some(header.value.clone()) };
            before = rest;
        }
    }
    None
}

/// 答えになる値。`index` はヘッダーの何番目か。
fn find(state: &mut Asking<'_>, request: u32, info: u32, buffer: Va, index: u32, kind: Encoding) -> Result<Result<Found, WinError>, Halt> {
    let not_found = WinError::code::<12150>();
    let code = info & 0xffff;
    let request_side = info & REQUEST_SIDE != 0;
    if info & !(REQUEST_SIDE | NUMBER | 0xffff) != 0 {
        return Err(case(WininetCase::UnmeasuredQuery));
    }
    let Some(Entry { node: Node::Request { verb, path, headers, sent, response, .. }, .. }) = state.wire.handles.get(request) else { return Ok(Err(WinError::INVALID_HANDLE)) };
    let fixed = |value: &[u8]| Ok(Ok(Found { value: value.to_vec(), header: false }));
    let answered: Option<&Head> = response.as_deref();
    if let Some(head) = answered.filter(|_| !request_side) {
        return match code {
            VERSION => fixed(&head.version),
            STATUS_CODE => fixed(head.status.to_string().as_bytes()),
            STATUS_TEXT => fixed(&head.reason),
            RAW => fixed(&[head.raw(b"\0").as_slice(), b"\0"].concat()),
            RAW_CRLF => fixed(&[head.raw(b"\r\n").as_slice(), b"\r\n"].concat()),
            METHOD => fixed(verb),
            _ => named(state, code, buffer, (&head.headers.clone(), index), kind),
        };
    }
    match code {
        VERSION => fixed(b"HTTP/1.1"),
        STATUS_CODE if !request_side => fixed(b"0"),
        METHOD if request_side => fixed(verb),
        RAW_CRLF if request_side && sent.is_some() => fixed(sent.as_deref().absent_default(Absent::Omitted)),
        RAW if request_side && sent.is_some() => Err(case(WininetCase::UnmeasuredQuery)),
        RAW if request_side && sent.is_none() => fixed(&raw(verb, path, headers, b"\0")),
        RAW_CRLF if request_side && sent.is_none() => {
            let mut text = raw(verb, path, headers, b"\r\n");
            text.extend_from_slice(b"\r\n");
            fixed(&text)
        }
        RAW_CRLF => fixed(b"\r\n\r\n"),
        _ if !request_side => Ok(Err(not_found)),
        _ => {
            let headers = headers.clone();
            named(state, code, buffer, (&headers, index), kind)
        }
    }
}

/// ヘッダーの名前の種類か `HTTP_QUERY_CUSTOM` の値。
fn named(state: &mut Asking<'_>, code: u32, buffer: Va, (headers, index): (&[Header], u32), kind: Encoding) -> Result<Result<Found, WinError>, Halt> {
    if code >= UNKNOWN && code != CUSTOM {
        return Ok(Err(WinError::INVALID_PARAMETER));
    }
    let name = if code == CUSTOM {
        match read(&mut state.wire.guest, buffer, kind)? {
            Some(name) => name,
            None => return Ok(Err(WinError::INVALID_PARAMETER)),
        }
    } else {
        match NAMES.get(sake_num::host_len(code)) {
            Some(name) if !name.is_empty() => name.as_bytes().to_vec(),
            _ => return Err(case(WininetCase::UnmeasuredQuery)),
        }
    };
    Ok(nth_named(headers, &name, index).map(|value| Found { value, header: true }).ok_or(WinError::code::<12150>()))
}

/// `HttpQueryInfo(要求, 種類, 入れ物, 大きさ, 位置)`。
///
/// # 契約
/// - 拒む: 数の指定が数でない値に当たる、書けない出力先は `Refused`
/// - 後: 要求でないハンドルは ERROR_INVALID_HANDLE か ERROR_INTERNET_INCORRECT_HANDLE_TYPE、大きさの番地が NULL なら ERROR_INVALID_PARAMETER。入れ物が NULL か
///   小さければ要る大きさ (終わりの 0 を含むバイト) を書いて ERROR_INSUFFICIENT_BUFFER。他は値と大きさ (終わりの 0 を含まないバイト) を書き、ヘッダーなら位置を
///   一つ進める @test(raw_headers_end_every_line) @test(sake::guests wininethandles::the_default_host_matches_windows)
fn query(mut state: Asking<'_>, (request, info, buffer, size, index): (Hinternet, Number, Va, Va, Va), kind: Encoding) -> Result<Answer, Halt> {
    match state.wire.handles.get(request.0) {
        None => return Ok(refuse(WinError::INVALID_HANDLE)),
        Some(Entry { node: Node::Request { .. }, .. }) => {}
        Some(_) => return Ok(refuse(WinError::code::<12018>())),
    }
    if size.get() == 0 {
        return Ok(refuse(WinError::INVALID_PARAMETER));
    }
    let at = if index.get() == 0 { 0 } else { word(&mut state.wire.guest, index)? };
    let found = match find(&mut state, request.0, info.0, buffer, at, kind)? {
        Ok(found) => found,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let room = word(&mut state.wire.guest, size)?;
    let guest = &mut state.wire.guest;
    if info.0 & NUMBER != 0 {
        let number = core::str::from_utf8(&found.value).ok().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| case(WininetCase::UnmeasuredQuery))?;
        if !deliver_word(guest, Output { buffer, size, room }, number)? {
            return Ok(refuse(WinError::INSUFFICIENT_BUFFER));
        }
    } else {
        let bytes = shaped(&found.value, kind, state.code_page)?;
        let length = sake_num::len32(bytes.len()).ok_or_else(|| case(WininetCase::LongText))?;
        // W は大きさ (バイト) の内部の ANSI の入れ物に取ってから UTF-16 にするので、その入れ物に入れば、UTF-16 が入らなくても位置を進める
        let taken = kind == Encoding::Wide && found.header && buffer.get() != 0 && sake_num::len32(found.value.len()).is_some_and(|bytes| bytes < room);
        if !deliver(guest, Output { buffer, size, room }, bytes, kind, length)? {
            if taken && index.get() != 0 {
                put(guest, index, &at.saturating_add(1).to_le_bytes())?;
            }
            return Ok(refuse(WinError::INSUFFICIENT_BUFFER));
        }
    }
    if found.header && index.get() != 0 {
        put(guest, index, &at.saturating_add(1).to_le_bytes())?;
    }
    Ok(done())
}

/// `HttpQueryInfoA`。
pub fn query_a(state: Asking<'_>, args: (Hinternet, Number, Va, Va, Va)) -> Result<Answer, Halt> {
    query(state, args, Encoding::Ansi)
}

/// `HttpQueryInfoW`。
pub fn query_w(state: Asking<'_>, args: (Hinternet, Number, Va, Va, Va)) -> Result<Answer, Halt> {
    query(state, args, Encoding::Wide)
}
