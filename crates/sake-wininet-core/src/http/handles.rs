//! ハンドルを開く・閉じる関数。

use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{SizeT, StringListAt};
use sake_winapi::step::{Answer, Halt};

use super::strings::{pointer, read};
use super::{Entry, FALSE, Header, Hinternet, Node, Wire, case, refuse};
use crate::WininetCase;
use crate::auth::{Credentials, Login};

/// INTERNET_FLAG_SECURE。
const SECURE: u32 = 0x0080_0000;
/// INTERNET_SERVICE_FTP。
const FTP: u32 = 1;
/// INTERNET_SERVICE_HTTP。
const HTTP: u32 = 3;
/// HTTP の既定のポート。
const HTTP_PORT: u16 = 80;
/// INTERNET_FLAG_ASYNC。
const ASYNC: u32 = 0x1000_0000;
/// 受け付ける型の文字列の上限の数。
const ACCEPT_LIMIT: u32 = 128;

/// ハンドルを足して返す。
fn made(state: Wire<'_>, entry: Entry) -> Result<Answer, Halt> {
    let parent = entry.parent;
    let handle = state.handles.insert(entry)?;
    if parent != 0 {
        state.handles.created(parent, handle);
    }
    Ok(Answer::fail(WinError::SUCCESS, handle))
}

/// `InternetOpen(名乗り, 種類, 代理, 代理を通さない相手, フラグ)`。
///
/// # 契約
/// - 後: 種類 0・1・4 と、代理の名前のある 3 はハンドルを返し、他は NULL と ERROR_INVALID_PARAMETER @test(handles_form_a_tree) @test(sake::guests wininethandles::the_default_host_matches_windows)
fn open(mut state: Wire<'_>, (agent, kind, proxy, flags): (Va, Number, Va, Flags), strings: Encoding) -> Result<Answer, Halt> {
    match kind.0 {
        0 | 1 | 4 => {}
        3 if proxy.get() != 0 => {}
        _ => return Ok(refuse(WinError::INVALID_PARAMETER)),
    }
    let agent = read(&mut state.guest, agent, strings)?.absent_default(Absent::Omitted);
    let timeouts = state.handles.defaults;
    made(state, Entry { parent: 0, timeouts, context: 0, node: Node::Internet { agent, asynchronous: flags.0 & ASYNC != 0 } })
}

/// `InternetOpenA`。
pub fn open_a(state: Wire<'_>, (agent, kind, proxy, _, flags): (Va, Number, Va, Va, Flags)) -> Result<Answer, Halt> {
    open(state, (agent, kind, proxy, flags), Encoding::Ansi)
}

/// `InternetOpenW`。
pub fn open_w(state: Wire<'_>, (agent, kind, proxy, _, flags): (Va, Number, Va, Va, Flags)) -> Result<Answer, Halt> {
    open(state, (agent, kind, proxy, flags), Encoding::Wide)
}

/// `InternetConnect` の引数。
pub type ConnectArgs = (Hinternet, Va, Number, Va, Va, Number, Flags, SizeT);

/// `InternetConnect(親, 相手, ポート, 利用者, 合言葉, サービス, フラグ, 呼び出し側の値)`。
///
/// # 契約
/// - 後: 親が InternetOpen のハンドルでなければ ERROR_INVALID_HANDLE (NULL か閉じた) か ERROR_INTERNET_INCORRECT_HANDLE_TYPE。相手が空か
///   サービスが HTTP と FTP の他なら ERROR_INVALID_PARAMETER、FTP は ERROR_INTERNET_NAME_NOT_RESOLVED。他はポートを 16 ビットに切り詰め、0 は 80 にして
///   ハンドルを返す @test(handles_form_a_tree) @test(sake::guests wininethandles::the_default_host_matches_windows)
fn connect(mut state: Wire<'_>, (net, host, port, user, password, service, _, context): ConnectArgs, strings: Encoding) -> Result<Answer, Halt> {
    let timeouts = match state.handles.get(net.0) {
        None => return Ok(refuse(WinError::INVALID_HANDLE)),
        Some(Entry { node: Node::Internet { .. }, timeouts, .. }) => *timeouts,
        Some(_) => return Ok(refuse(WinError::code::<12018>())),
    };
    let host = read(&mut state.guest, host, strings)?.absent_default(Absent::Omitted);
    if host.is_empty() {
        return Ok(refuse(WinError::INVALID_PARAMETER));
    }
    match service.0 {
        HTTP => {}
        FTP => return Ok(refuse(WinError::code::<12007>())),
        _ => return Ok(refuse(WinError::INVALID_PARAMETER)),
    }
    let [low, high, ..] = port.0.to_le_bytes();
    let port = match u16::from_le_bytes([low, high]) {
        0 => HTTP_PORT,
        port => port,
    };
    let user = read(&mut state.guest, user, strings)?.absent_default(Absent::Omitted);
    let password = read(&mut state.guest, password, strings)?.absent_default(Absent::Omitted);
    made(state, Entry { parent: net.0, timeouts, context: context.0, node: Node::Connect { host, port, login: Login::given(Credentials { user, password }), owned: false } })
}

/// `InternetConnectA`。
pub fn connect_a(state: Wire<'_>, args: ConnectArgs) -> Result<Answer, Halt> {
    connect(state, args, Encoding::Ansi)
}

/// `InternetConnectW`。
pub fn connect_w(state: Wire<'_>, args: ConnectArgs) -> Result<Answer, Halt> {
    connect(state, args, Encoding::Wide)
}

/// `HttpOpenRequest` の引数。
pub type RequestArgs = (Hinternet, Va, Va, Va, Va, StringListAt, Flags, SizeT);

/// 前後の空白を除いた列。
fn trimmed(bytes: &[u8]) -> &[u8] {
    let start = bytes.iter().position(|&byte| byte != b' ').absent(Absent::NotFound, bytes.len());
    let end = bytes.iter().rposition(|&byte| byte != b' ').map(|last| last.saturating_add(1)).absent(Absent::NotFound, start);
    bytes.get(start..end).absent_default(Absent::PastEnd)
}

/// 受け付ける型の並びを `", "` でつなぐ。空の文字列は飛ばす。
fn accepted(state: &mut Wire<'_>, list: StringListAt, strings: Encoding) -> Result<Vec<u8>, Halt> {
    let mut joined: Vec<u8> = Vec::new();
    let (list, width) = (list.at(), list.width());
    if list.get() == 0 {
        return Ok(joined);
    }
    for index in 0..ACCEPT_LIMIT {
        let at = Va::new(list.get().wrapping_add(index.wrapping_mul(width.size())));
        let pointer = pointer(&mut state.guest, at, width)?;
        let Some(text) = read(&mut state.guest, Va::new(pointer), strings)? else { return Ok(joined) };
        if !text.is_empty() {
            if !joined.is_empty() {
                joined.extend_from_slice(b", ");
            }
            joined.extend(text);
        }
    }
    Err(case(WininetCase::LongText))
}

/// `HttpOpenRequest(接続, 方法, 道, 版, 参照元, 受け付ける型, フラグ, 呼び出し側の値)`。版は要求の行に使わない。
///
/// # 契約
/// - 拒む: 方法にタブがあれば `Refused`
/// - 後: 親が接続でなければ ERROR_INVALID_HANDLE か ERROR_INTERNET_INCORRECT_HANDLE_TYPE。方法は前後の空白を除き、空か NULL は GET、中に空白があれば
///   ERROR_INVALID_PARAMETER。道は空か NULL なら `/`、他はそのまま。参照元と受け付ける型はヘッダーにする @test(handles_form_a_tree) @test(sake::guests wininethandles::the_default_host_matches_windows)
fn open_request(mut state: Wire<'_>, (connection, verb, path, _, referrer, accept, flags, context): RequestArgs, strings: Encoding) -> Result<Answer, Halt> {
    let timeouts = match state.handles.get(connection.0) {
        None => return Ok(refuse(WinError::INVALID_HANDLE)),
        Some(Entry { node: Node::Connect { .. }, timeouts, .. }) => *timeouts,
        Some(_) => return Ok(refuse(WinError::code::<12018>())),
    };
    let given = read(&mut state.guest, verb, strings)?.absent_default(Absent::Omitted);
    let verb = match trimmed(&given) {
        [] => b"GET".to_vec(),
        inner if inner.contains(&b' ') => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
        inner if inner.contains(&b'\t') => return Err(case(WininetCase::UnmeasuredOpen)),
        inner => inner.to_vec(),
    };
    let path = read(&mut state.guest, path, strings)?.filter(|path| !path.is_empty()).absent_with(Absent::Omitted, || b"/".to_vec());
    let mut headers = Vec::new();
    let referrer = read(&mut state.guest, referrer, strings)?.absent_default(Absent::Omitted);
    let referrer = trimmed(&referrer);
    if !referrer.is_empty() {
        headers.push(Header { name: b"Referer".to_vec(), value: referrer.to_vec() });
    }
    let accept = accepted(&mut state, accept, strings)?;
    if !accept.is_empty() {
        headers.push(Header { name: b"Accept".to_vec(), value: accept });
    }
    let node = Node::Request { verb, path, secure: flags.0 & SECURE != 0, headers, flags: flags.0, security: super::security::Mask::default(), sent: None, response: None, moved: None, login: Login::default(), auth: Box::default(), report: None, revalidating: false };
    made(state, Entry { parent: connection.0, timeouts, context: context.0, node })
}

/// `HttpOpenRequestA`。
pub fn open_request_a(state: Wire<'_>, args: RequestArgs) -> Result<Answer, Halt> {
    open_request(state, args, Encoding::Ansi)
}

/// `HttpOpenRequestW`。
pub fn open_request_w(state: Wire<'_>, args: RequestArgs) -> Result<Answer, Halt> {
    open_request(state, args, Encoding::Wide)
}
