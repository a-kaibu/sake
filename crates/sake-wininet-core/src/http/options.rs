//! `InternetQueryOption` と `InternetSetOption`。

use sake_winapi::encoding::Encoding;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::query::Asking;
use super::strings::{Output, deliver, deliver_bytes, deliver_word, put, read_counted, shaped, word};
use super::url::Target;
use super::{Hinternet, Node, Timeouts, Wire, case, done, refuse};
use crate::WininetCase;

/// INTERNET_OPTION_CONNECT_TIMEOUT。
const CONNECT_TIMEOUT: u32 = 2;
/// INTERNET_OPTION_SEND_TIMEOUT。
const SEND_TIMEOUT: u32 = 5;
/// INTERNET_OPTION_RECEIVE_TIMEOUT。
const RECEIVE_TIMEOUT: u32 = 6;
/// INTERNET_OPTION_HANDLE_TYPE。
const HANDLE_TYPE: u32 = 9;
/// INTERNET_OPTION_PARENT_HANDLE。
const PARENT: u32 = 21;
/// INTERNET_OPTION_USERNAME。
const USERNAME: u32 = 28;
/// INTERNET_OPTION_PASSWORD。
const PASSWORD: u32 = 29;
/// INTERNET_OPTION_SECURITY_FLAGS。
const SECURITY_FLAGS: u32 = 31;
/// INTERNET_OPTION_REQUEST_FLAGS。
const REQUEST_FLAGS: u32 = 23;
/// INTERNET_OPTION_URL。
const URL: u32 = 34;
/// INTERNET_OPTION_USER_AGENT。
const AGENT: u32 = 41;
/// INTERNET_OPTION_CONTEXT_VALUE。
const CONTEXT: u32 = 45;

/// 答える値。
enum Value {
    Word(u32),
    /// 番地の幅の値 (ハンドルと呼び出し側の値)。
    Long(u64),
    Text(Vec<u8>),
}

/// ハンドル `handle` のオプション `id` の値か、失敗。
fn value(state: &Asking<'_>, handle: u32, id: u32, kind: Encoding) -> Result<Result<Value, WinError>, Halt> {
    let handles = &*state.wire.handles;
    if handle == 0 {
        let defaults = handles.defaults;
        return match id {
            CONNECT_TIMEOUT => Ok(Ok(Value::Word(defaults.connect))),
            SEND_TIMEOUT => Ok(Ok(Value::Word(defaults.send))),
            RECEIVE_TIMEOUT => Ok(Ok(Value::Word(defaults.receive))),
            _ => Err(case(WininetCase::UnmeasuredOption)),
        };
    }
    let Some(entry) = handles.get(handle) else { return Ok(Err(WinError::INVALID_HANDLE)) };
    let parent = handles.get(entry.parent);
    let wrong = Ok(Err(WinError::code::<12018>()));
    let text = |bytes: &[u8]| Ok(Ok(Value::Text(bytes.to_vec())));
    let number = |value: u32| Ok(Ok(Value::Word(value)));
    let long = |value: u64| Ok(Ok(Value::Long(value)));
    match (id, &entry.node) {
        (CONNECT_TIMEOUT, _) => number(entry.timeouts.connect),
        (SEND_TIMEOUT, _) => number(entry.timeouts.send),
        (RECEIVE_TIMEOUT, _) => number(entry.timeouts.receive),
        (HANDLE_TYPE, Node::Internet { .. }) => number(1),
        (HANDLE_TYPE, Node::Connect { .. }) => number(4),
        (HANDLE_TYPE, Node::Request { .. }) => number(13),
        (PARENT, _) => long(u64::from(entry.parent)),
        (CONTEXT, _) => long(entry.context),
        (SECURITY_FLAGS, Node::Request { secure, response, security, .. }) => number(security.reported(*secure && response.is_some())),
        (REQUEST_FLAGS, Node::Request { report: Some(report), .. }) => number(*report),
        (AGENT, Node::Internet { agent, .. }) => text(agent),
        (USERNAME, Node::Connect { login, .. }) => text(&login.credentials.user),
        (PASSWORD, Node::Connect { login, .. }) => text(&login.credentials.password),
        // 要求に設定していない欄は接続のものを答える
        (USERNAME, Node::Request { login, .. }) if !login.credentials.user.is_empty() => text(&login.credentials.user),
        (PASSWORD, Node::Request { login, .. }) if !login.credentials.password.is_empty() => text(&login.credentials.password),
        (USERNAME, Node::Request { .. }) => match parent.map(|parent| &parent.node) {
            Some(Node::Connect { login, .. }) => text(&login.credentials.user),
            _ => Err(case(WininetCase::UnmeasuredOption)),
        },
        (PASSWORD, Node::Request { .. }) => match parent.map(|parent| &parent.node) {
            Some(Node::Connect { login, .. }) => text(&login.credentials.password),
            _ => Err(case(WininetCase::UnmeasuredOption)),
        },
        (URL, Node::Request { path, secure, moved, .. }) => match parent.map(|parent| &parent.node) {
            Some(Node::Connect { host, port, .. }) => {
                let (host, port) = match moved {
                    Some(server) => (&server.host, &server.port),
                    None => (host, port),
                };
                let target = Target { secure: *secure, host, port: *port, path };
                let url = target.url().map_err(|_| case(WininetCase::UnmeasuredUrl))?;
                // W は ASCII でない名前を %xx にせず UTF-16 にする。形は測っていない
                if kind == Encoding::Wide && !host.is_ascii() {
                    return Err(case(WininetCase::NonAsciiText));
                }
                text(&url)
            }
            _ => Err(case(WininetCase::UnmeasuredOption)),
        },
        (AGENT | URL, _) => wrong,
        _ => Err(case(WininetCase::UnmeasuredOption)),
    }
}

/// `InternetQueryOption(ハンドル, 番号, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 測っていないオプション、ASCII でない文字列を W で答える、書けない出力先は `Refused`
/// - 後: 知らないハンドルは ERROR_INVALID_HANDLE、そのハンドルの種類に無いオプションは ERROR_INTERNET_INCORRECT_HANDLE_TYPE (失敗は大きさに 0 を書く)。数は 4 バイトで書く。文字列は
///   入れ物が終わりの 0 を含むバイト数に足りなければその大きさを書いて ERROR_INSUFFICIENT_BUFFER、足りれば文字列と終わりの 0 と、文字の数を書く
///   @test(sake::guests wininethandles::the_default_host_matches_windows)
fn query(mut state: Asking<'_>, (handle, id, output, size): (Hinternet, Number, WordOut, Va), kind: Encoding) -> Result<Answer, Halt> {
    if size.get() == 0 {
        return Err(case(WininetCase::UnmeasuredOption));
    }
    let value = match value(&state, handle.0, id.0, kind)? {
        Ok(value) => value,
        Err(error) => {
            put(&mut state.wire.guest, size, &0u32.to_le_bytes())?;
            return Ok(refuse(error));
        }
    };
    let buffer = output.at();
    let room = word(&mut state.wire.guest, size)?;
    let guest = &mut state.wire.guest;
    match value {
        Value::Word(word) => {
            if !deliver_word(guest, Output { buffer, size, room }, word)? {
                return Ok(refuse(WinError::INSUFFICIENT_BUFFER));
            }
        }
        Value::Long(long) => {
            // 32 ビットの呼び出しが得る値は 4 GiB より下なので、幅の違う書き戻し先へ収まらない値は無い
            let bytes = output.encoded_long(long).map_err(|_| case(WininetCase::UnmeasuredOption))?;
            if !deliver_bytes(guest, Output { buffer, size, room }, &bytes)? {
                return Ok(refuse(WinError::INSUFFICIENT_BUFFER));
            }
        }
        Value::Text(text) => {
            if kind == Encoding::Wide && !text.is_ascii() {
                return Err(case(WininetCase::NonAsciiText));
            }
            let bytes = shaped(&text, kind, state.code_page)?;
            let chars = sake_num::len32(text.len()).ok_or_else(|| case(WininetCase::LongText))?;
            if !deliver(guest, Output { buffer, size, room }, bytes, kind, chars)? {
                return Ok(refuse(WinError::INSUFFICIENT_BUFFER));
            }
        }
    }
    Ok(done())
}

/// `InternetQueryOptionA`。
pub fn query_a(state: Asking<'_>, args: (Hinternet, Number, WordOut, Va)) -> Result<Answer, Halt> {
    query(state, args, Encoding::Ansi)
}

/// `InternetQueryOptionW`。
pub fn query_w(state: Asking<'_>, args: (Hinternet, Number, WordOut, Va)) -> Result<Answer, Halt> {
    query(state, args, Encoding::Wide)
}

/// `InternetSetOption(ハンドル, 番号, 値, 大きさ)` (時間切れの三つ、INTERNET_OPTION_SECURITY_FLAGS、利用者の名前と合言葉)。
///
/// # 契約
/// - 拒む: 他の番号、接続と要求のほかのハンドルや大きさ 0 の利用者の名前と合言葉は `Refused`
/// - 後: 利用者の名前と合言葉は接続か要求のハンドルに覚え、次の認証で覚えより先に使う。値は大きさの文字の数までで、0 で終わる
///   @test(sake::guests wininetauth::the_default_host_matches_windows)
/// - 後: INTERNET_OPTION_SECURITY_FLAGS は要求のハンドルに指定を足し、要求でないハンドル (NULL を含む) と大きさの違いは 203 で失敗する @test(set_flags_accumulate)
/// - 後: 時間切れは、NULL の値は ERROR_INVALID_PARAMETER、大きさが 4 でなければ ERROR_INTERNET_BAD_OPTION_LENGTH。ハンドルが NULL なら後で開くハンドルが写す値を、
///   他はそのハンドルの値を変える @test(sake::guests wininethandles::the_default_host_matches_windows)
fn set(mut state: Wire<'_>, (handle, id, buffer, size): (Hinternet, Number, Va, Number), kind: Encoding) -> Result<Answer, Halt> {
    if id.0 == SECURITY_FLAGS {
        return set_security(state, handle.0, buffer, size.0);
    }
    if matches!(id.0, USERNAME | PASSWORD) {
        return set_login(state, handle.0, id.0 == USERNAME, (buffer, size.0), kind);
    }
    if !matches!(id.0, CONNECT_TIMEOUT | SEND_TIMEOUT | RECEIVE_TIMEOUT) {
        return Err(case(WininetCase::UnmeasuredOption));
    }
    if buffer.get() == 0 {
        return Ok(refuse(WinError::INVALID_PARAMETER));
    }
    if size.0 != 4 {
        return Ok(refuse(WinError::code::<12010>()));
    }
    let value = word(&mut state.guest, buffer)?;
    if handle.0 == 0 {
        state.handles.defaults = changed(state.handles.defaults, id.0, value);
        return Ok(done());
    }
    let Some(entry) = state.handles.get_mut(handle.0) else { return Ok(refuse(WinError::INVALID_HANDLE)) };
    entry.timeouts = changed(entry.timeouts, id.0, value);
    Ok(done())
}

/// `InternetSetOptionA`。
pub fn set_a(state: Wire<'_>, args: (Hinternet, Number, Va, Number)) -> Result<Answer, Halt> {
    set(state, args, Encoding::Ansi)
}

/// `InternetSetOptionW`。
pub fn set_w(state: Wire<'_>, args: (Hinternet, Number, Va, Number)) -> Result<Answer, Halt> {
    set(state, args, Encoding::Wide)
}

/// 利用者の名前 (`user`) か合言葉を接続か要求のハンドルに覚える。
fn set_login(mut state: Wire<'_>, handle: u32, user: bool, (buffer, size): (Va, u32), kind: Encoding) -> Result<Answer, Halt> {
    if buffer.get() == 0 || size == 0 {
        return Err(case(WininetCase::UnmeasuredOption));
    }
    let mut value = read_counted(&mut state.guest, buffer, sake_num::host_len(size), kind)?;
    if let Some(end) = value.iter().position(|&byte| byte == 0) {
        value.truncate(end);
    }
    let Some(entry) = state.handles.get_mut(handle) else { return Ok(refuse(WinError::INVALID_HANDLE)) };
    let (Node::Connect { login, .. } | Node::Request { login, .. }) = &mut entry.node else {
        return Err(case(WininetCase::UnmeasuredOption));
    };
    if user {
        login.credentials.user = value;
    } else {
        login.credentials.password = value;
    }
    login.fresh = true;
    Ok(done())
}

/// 要求の確かめない検査の指定を足す。
fn set_security(mut state: Wire<'_>, handle: u32, buffer: Va, size: u32) -> Result<Answer, Halt> {
    if buffer.get() == 0 {
        return Ok(refuse(WinError::INVALID_PARAMETER));
    }
    if size != 4 {
        return Ok(refuse(WinError::code::<203>()));
    }
    let value = word(&mut state.guest, buffer)?;
    let Some(entry) = state.handles.get_mut(handle) else {
        return Ok(refuse(if handle == 0 { WinError::code::<203>() } else { WinError::INVALID_HANDLE }));
    };
    let Node::Request { security, .. } = &mut entry.node else {
        return Ok(refuse(WinError::code::<203>()));
    };
    *security = security.adding(value);
    Ok(done())
}

/// 番号 `id` の時間切れを `value` にした時間切れ。
const fn changed(mut timeouts: Timeouts, id: u32, value: u32) -> Timeouts {
    match id {
        CONNECT_TIMEOUT => timeouts.connect = value,
        SEND_TIMEOUT => timeouts.send = value,
        _ => timeouts.receive = value,
    }
    timeouts
}
