//! TLS の要求。握手と証明書の検査は呼ぶ側の役で、この試験がする。通信の表を通るのは平文。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::handles::NetOwner;
use sake_net_core::inet::Endpoint;
use sake_net_core::inet::outbound::{Checks, Distrust, Outbound, SecureOutbound};
use sake_net_core::winsock::Machine;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;

use super::compose::{Composed, Leg, compose};
use super::names_tests::{line, pumped};
use super::redirect::default_port;
use super::options::{query_a, set_a as set};
use super::security::Mask;
use super::query::Asking;
use super::response::Response;
use super::transfer::{Destination, Exchanges, Journey, Pumped};
use super::{Entry, Handles, Hinternet, Node, Timeouts, Wire};

const REPLY: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";

fn started(net: &mut Machine<NetOwner>, exchanges: &mut Exchanges, host: &str, secure: bool, ignored: Checks) -> bool {
    let target = Destination { host: host.as_bytes().to_vec(), port: 443, secure, ignored };
    let journey = Journey { session: 1, target, bytes: b"GET / HTTP/1.1\r\n\r\n".to_vec(), headless: false, timeouts: Timeouts::default() };
    exchanges.start(&mut line(net), 7, journey)
}

fn online() -> Machine<NetOwner> {
    let mut net = Machine::default();
    net.open_network([192, 0, 2, 1]);
    net
}

fn distrusts() -> impl Strategy<Value = (Distrust, WinError)> {
    prop_oneof![
        Just((Distrust::Issuer, WinError::code::<12045>())),
        Just((Distrust::Date, WinError::code::<12037>())),
        Just((Distrust::Name, WinError::code::<12038>())),
        Just((Distrust::Handshake, WinError::code::<12029>())),
        Just((Distrust::Garbled, WinError::code::<12157>())),
        Just((Distrust::Usage, WinError::code::<12169>())),
    ]
}

proptest! {
    /// TLS の接続は相手の名前を添えて頼み、信じた相手とは平文を運ぶ。
    #[test]
    fn a_secure_request_names_its_server(last in 1u8.., secure: bool, name: bool) {
        let mut net = online();
        let mut exchanges = Exchanges::default();
        let host = format!("203.0.113.{last}");
        let lax = Checks { name, ..Checks::default() };
        let ready = started(&mut net, &mut exchanges, &host, secure, lax);
        prop_assert!(ready);
        let asked = net.secure_dials();
        let plain = net.dials();
        prop_assert_eq!(asked.len(), usize::from(secure));
        prop_assert_eq!(plain.len(), usize::from(!secure));
        let dialer = match (asked.into_iter().next(), plain.into_iter().next()) {
            (Some((dialer, _, asked)), _) => {
                prop_assert_eq!(asked.name, host);
                prop_assert_eq!(asked.ignored, lax);
                dialer
            }
            (None, Some((dialer, _))) => dialer,
            (None, None) => return Err(TestCaseError::fail("つなぎが頼まれていない")),
        };
        let socket = net.dialled(dialer, Endpoint { address: [192, 0, 2, 1], port: 50000 }).map_err(|_| TestCaseError::fail("表が食い違う"))?;
        let Some(socket) = socket else { return Err(TestCaseError::fail("接続が捨てられた")) };
        pumped(&mut net, &mut exchanges, 7);
        prop_assert_eq!(Outbound::send(&mut net, &socket, REPLY).ok(), Some(REPLY.len()));
        prop_assert_eq!(pumped(&mut net, &mut exchanges, 7), Some(Pumped::Done));
    }

    /// 信じられない相手への要求は、訳ごとのエラーで失敗し、別の番地を試さない。
    #[test]
    fn a_distrusted_server_fails_with_its_reason((why, wanted) in distrusts()) {
        let mut net = online();
        let mut exchanges = Exchanges::default();
        let ready = started(&mut net, &mut exchanges, "203.0.113.7", true, Checks::default());
        prop_assert!(ready);
        for (dialer, _, _) in net.secure_dials() {
            net.distrusted(dialer, why);
        }
        prop_assert_eq!(pumped(&mut net, &mut exchanges, 7), Some(Pumped::Failed(wanted)));
        prop_assert!(net.secure_dials().is_empty());
    }

    /// 機械の中には TLS を話す相手が居ないので、127.0.0.0/8 への TLS は 12029。
    #[test]
    fn a_secure_request_to_the_machine_itself_cannot_connect(last: u8) {
        let mut net = online();
        let mut exchanges = Exchanges::default();
        let ready = started(&mut net, &mut exchanges, &format!("127.0.0.{last}"), true, Checks::default());
        prop_assert!(ready);
        prop_assert_eq!(pumped(&mut net, &mut exchanges, 7), Some(Pumped::Failed(WinError::code::<12029>())));
    }

    /// INTERNET_OPTION_SECURITY_FLAGS は指定に、TLS の返事を受けた要求なら 0x20000001 を足したもの。
    #[test]
    fn security_flags_follow_a_secure_response(secure: bool, answered: bool, mask in any::<u32>()) {
        let mut response = Response::new(false);
        response.push(REPLY).map_err(|_| TestCaseError::fail("返事を読めない"))?;
        let response = if answered { response.head().cloned() } else { None };
        let mut handles = Handles::default();
        let request = opened_request(&mut handles, secure, Mask::default().adding(mask), response)?;
        let mut memory: BTreeMap<u32, u8> = (0x1000..0x1010).map(|at| (at, 0)).collect();
        let word = queried(&mut handles, &mut memory, request)?;
        let kept = mask & 0x1_3380;
        prop_assert_eq!(word, Mask::default().adding(mask).reported(secure && answered));
        prop_assert_eq!(word, if secure && answered { kept | 0x2000_0001 } else { kept });
    }

    /// 指定は足すだけ。要求でないハンドルと大きさの違いは 203。旗の名前と期限の無視だけが送るときに足される。
    #[test]
    fn set_flags_accumulate(first: u32, second: u32, size in prop_oneof![Just(4u32), 0u32..9], flags: u32) {
        let mut handles = Handles::default();
        let request = opened_request(&mut handles, true, Mask::default(), None)?;
        let internet = handles.insert(Entry { parent: 0, timeouts: Timeouts::default(), context: 0, node: Node::Internet { agent: Vec::new(), asynchronous: false } }).map_err(|_| TestCaseError::fail("ハンドル"))?;
        let mut memory: BTreeMap<u32, u8> = (0x1000..0x1010).map(|at| (at, 0)).collect();
        for (handle, value) in [(request, first), (request, second), (internet, first), (0, first)] {
            for (at, byte) in (0x1004u32..).zip(value.to_le_bytes()) {
                memory.insert(at, byte);
            }
            let wire = Wire { guest: Guest::sole(&mut memory), handles: &mut handles };
            let answer = set(wire, (Hinternet(handle), Number(31), Va::new(0x1004), Number(size))).map_err(|_| TestCaseError::fail("設定"))?;
            let done = handle == request && size == 4;
            prop_assert_eq!(answer.value, u32::from(done));
            if !done {
                prop_assert_eq!(answer.error, Some(WinError::code::<203>()));
            }
        }
        let held = queried(&mut handles, &mut memory, request)?;
        let wanted = if size == 4 { Mask::default().adding(first).adding(second) } else { Mask::default() };
        prop_assert_eq!(held, wanted.reported(false));
        prop_assert_eq!(held, (first | second) & if size == 4 { 0x1_3380 } else { 0 });
        let sent = wanted.opened(flags).reported(false);
        prop_assert_eq!(sent, held | (flags & 0x3000));
        let lax = wanted.opened(flags).ignored();
        prop_assert_eq!([lax.issuer, lax.usage, lax.date, lax.name], [0x100, 0x200, 0x2000, 0x1000].map(|bit| sent & bit != 0));
    }
}

fn opened_request(handles: &mut Handles, secure: bool, security: Mask, response: Option<super::head::Head>) -> Result<u32, TestCaseError> {
    let node = Node::Request { verb: b"GET".to_vec(), path: b"/".to_vec(), secure, headers: Vec::new(), flags: 0, security, sent: None, response: response.map(Box::new), moved: None, login: crate::auth::Login::default(), auth: Box::default(), report: None, revalidating: false };
    handles.insert(Entry { parent: 0, timeouts: Timeouts::default(), context: 0, node }).map_err(|_| TestCaseError::fail("ハンドル"))
}

/// `InternetQueryOption(INTERNET_OPTION_SECURITY_FLAGS)` の答え。
fn queried(handles: &mut Handles, memory: &mut BTreeMap<u32, u8>, request: u32) -> Result<u32, TestCaseError> {
    memory.insert(0x1008, 4);
    let asking = Asking { wire: Wire { guest: Guest::sole(memory), handles }, code_page: CodePage::Japanese };
    let answer = query_a(asking, (Hinternet(request), Number(31), WordOut::narrow(Va::new(0x1000)), Va::new(0x1008)));
    prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(1));
    Ok(u32::from_le_bytes(core::array::from_fn(|at| memory.range(0x1000..).nth(at).map(|(_, &byte)| byte).absent(Absent::PastEnd, 0))))
}

proptest! {
    /// 形の既定のポートは `Host` に書かず、同じハンドルの送り直しは KEEP_CONNECTION が無ければ `Connection: Keep-Alive` を最後に足す。
    #[test]
    fn resent_requests_and_default_ports(secure: bool, resent: bool, keep: bool, port in prop_oneof![Just(80u16), Just(443), 1u16..]) {
        let composed = Composed { verb: b"GET", path: b"/a", headers: &[], agent: b"probe", host: b"localhost", port, body: b"", keep_connection: keep, reload: true, leg: Leg::First, secure, resent, cookies: crate::http::compose::Cookies::Jar(None), authorization: None , conditions: &[]};
        let bytes = compose(&composed).map_err(|_| TestCaseError::fail("組めない"))?;
        let usual = default_port(secure);
        prop_assert_eq!(usual, if secure { 443 } else { 80 });
        let host = if port == usual { "Host: localhost\r\n".to_owned() } else { ["Host: localhost:", port.to_string().as_str(), "\r\n"].concat() };
        let kept = if keep { "Connection: Keep-Alive\r\n" } else { "" };
        let added = if resent && !keep { "Connection: Keep-Alive\r\n" } else { "" };
        let wanted = ["GET /a HTTP/1.1\r\nUser-Agent: probe\r\n", host.as_str(), kept, "Cache-Control: no-cache\r\n", added, "\r\n"].concat();
        prop_assert_eq!(bytes, wanted.into_bytes());
    }
}
