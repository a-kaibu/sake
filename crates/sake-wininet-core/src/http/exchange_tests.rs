use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};

use super::Header;
use super::compose::{Composed, Leg, compose};
use super::head::{Broken, Head};
use super::response::Response;

fn composed<'a>(verb: &'a [u8], path: &'a [u8], headers: &'a [Header], body: &'a [u8]) -> Composed<'a> {
    Composed { verb, path, headers, agent: b"sake test", host: b"127.0.0.1", port: 38765, body, keep_connection: false, reload: true, leg: Leg::First, secure: false, resent: false, cookies: super::compose::Cookies::Caller, authorization: None , conditions: &[]}
}

#[test]
fn measured_requests_compose() {
    let text = |request: &Composed<'_>| compose(request).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let tail = "User-Agent: sake test\r\nHost: 127.0.0.1:38765\r\n";
    assert_eq!(text(&composed(b"GET", b"/plain", &[], b"")), Ok(format!("GET /plain HTTP/1.1\r\n{tail}Cache-Control: no-cache\r\n\r\n")));
    assert_eq!(text(&composed(b"PUT", b"submit", &[], b"data")), Ok(format!("PUT /submit HTTP/1.1\r\n{tail}Content-Length: 4\r\nCache-Control: no-cache\r\n\r\ndata")));
    assert_eq!(text(&composed(b"DELETE", b"/a b?c d#e", &[], b"")), Ok(format!("DELETE /a%20b?c%20d#e HTTP/1.1\r\n{tail}Content-Length: 0\r\nCache-Control: no-cache\r\n\r\n")));
    let own = [Header { name: b"Host".to_vec(), value: b"other".to_vec() }, Header { name: b"User-Agent".to_vec(), value: b"mine".to_vec() }, Header { name: b"Connection".to_vec(), value: b"close".to_vec() }];
    assert_eq!(text(&composed(b"GET", b"/plain", &own, b"")), Ok("GET /plain HTTP/1.1\r\nHost: other\r\nUser-Agent: mine\r\nConnection: Close\r\nCache-Control: no-cache\r\n\r\n".to_owned()));
    let kept = Composed { keep_connection: true, ..composed(b"GET", b"/plain", &[], b"") };
    assert_eq!(text(&kept), Ok(format!("GET /plain HTTP/1.1\r\n{tail}Connection: Keep-Alive\r\nCache-Control: no-cache\r\n\r\n")));
}

/// 返事を全部渡して閉じた後の、生の見出しと本文。
fn whole(bytes: &[u8], headless: bool) -> Result<(Option<Vec<u8>>, Vec<u8>), Broken> {
    let mut response = Response::new(headless);
    response.push(bytes)?;
    response.close()?;
    let raw = response.head().map(|head| head.raw(b"\n"));
    let body = response.take(usize::MAX);
    Ok((raw, body))
}

fn read(bytes: &[u8]) -> Result<(String, String), Broken> {
    let (raw, body) = whole(bytes, false)?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Ok((raw.map(|raw| text(&raw)).absent_default(Absent::Omitted), text(&body)))
}

fn pair(raw: &str, body: &str) -> Result<(String, String), Broken> {
    Ok((raw.to_owned(), body.to_owned()))
}

#[test]
fn measured_responses_read() {
    assert_eq!(read(b"HTTP/1.1 200 OK\nContent-Length: 2\nX-A: 1\n\nhi"), pair("HTTP/1.1 200 OK\nContent-Length: 2\nX-A: 1\n", "hi"));
    assert_eq!(read(b"HTTP/1.1 204\r\n\r\n"), pair("HTTP/1.1 204 \n", ""));
    assert_eq!(read(b"HTTP/1.1 100 Continue\r\nX-Early: 1\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi"), pair("HTTP/1.1 200 OK\nContent-Length: 2\n", "hi"));
    let odd = b"HTTP/1.1  201   Made  It \r\nNoColonLine\r\n  folded\r\nSpaced : v\r\nEmpty:\r\n: nameless\r\nContent-Length: 2\r\n\r\nhiEXTRA";
    assert_eq!(read(odd), pair("HTTP/1.1 201 Made  It \nSpaced: v\nEmpty: \nContent-Length: 2\n", "hi"));
    assert_eq!(read(b"garbage\r\n\r\nbody"), pair("HTTP/1.0 200 OK\n", "garbage\r\n\r\nbody"));
    assert_eq!(read(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc"), pair("HTTP/1.1 200 OK\nContent-Length: 10\n", "abc"));
    let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 3\r\n\r\n5\r\nhello\r\n7;x=1\r\n world!\r\n0\r\nX-Trailer: t\r\n\r\n";
    assert_eq!(read(chunked), pair("HTTP/1.1 200 OK\nTransfer-Encoding: chunked\nContent-Length: 3\n", "hello world!"));
    assert_eq!(read(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\nab\r\n"), Err(Broken::Chunk));
    assert_eq!(read(b"HTTP/1.1 200 OK\r\nContent-Len"), pair("HTTP/1.1 200 OK\n", ""));
    assert_eq!(read(b""), Err(Broken::Empty));
}

#[test]
fn raw_head_ends_every_line() {
    let head = Head { headers: vec![Header { name: b"A".to_vec(), value: b"b".to_vec() }], ..Head::simple() };
    assert_eq!(head.raw(b"\r\n"), b"HTTP/1.0 200 OK\r\nA: b\r\n");
}

/// 返事らしいバイト。
fn reply() -> impl Strategy<Value = Vec<u8>> {
    let body = prop::collection::vec(any::<u8>(), 0..20);
    let framing = prop_oneof![Just(""), Just("Content-Length: 7\r\n"), Just("Transfer-Encoding: chunked\r\n")];
    let status = prop_oneof![Just("HTTP/1.1 200 OK\r\n"), Just("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.0 404 x\r\n"), Just("junk ")];
    (status, framing, body, any::<bool>()).prop_map(|(status, framing, body, broken)| {
        let mut bytes = [status.as_bytes(), framing.as_bytes(), b"\r\n"].concat();
        if framing.starts_with("Transfer") {
            let size = if broken { "q".to_owned() } else { format!("{:x}", body.len()) };
            bytes.extend([size.as_bytes(), b"\r\n", body.as_slice(), b"\r\n0\r\n\r\n"].concat());
        } else {
            bytes.extend(body);
        }
        bytes
    })
}

proptest! {
    #[test]
    fn split_feeding_reads_the_same(bytes in reply(), cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..6)) {
        let mut positions: Vec<usize> = cuts.iter().map(|cut| cut.index(bytes.len().saturating_add(1))).collect();
        positions.push(bytes.len());
        positions.sort_unstable();
        let mut response = Response::new(false);
        let mut from = 0;
        let mut outcome = Ok(());
        for to in positions {
            outcome = outcome.and_then(|()| response.push(bytes.get(from..to).absent_default(Absent::PastEnd)));
            from = to;
        }
        outcome = outcome.and_then(|()| response.close());
        let pieces = outcome.map(|()| (response.head().map(|head| head.raw(b"\n")), response.take(usize::MAX)));
        if pieces.is_ok() {
            prop_assert!(response.finished());
        }
        prop_assert_eq!(pieces, whole(&bytes, false));
    }

    #[test]
    fn composed_requests_end_with_the_body(body in prop::collection::vec(any::<u8>(), 0..30)) {
        let Ok(bytes) = compose(&composed(b"POST", b"/x", &[], &body)) else { return Err(TestCaseError::fail("compose")) };
        prop_assert!(bytes.ends_with(&body));
        prop_assert!(bytes.windows(4).any(|end| end == b"\r\n\r\n"));
    }
}
