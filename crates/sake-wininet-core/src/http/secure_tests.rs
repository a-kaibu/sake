//! TLS の要求。握手と証明書の検査は呼ぶ側の役で、この試験がする。通信の表を通るのは平文。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::handles::NetOwner;
use sake_net_core::inet::Endpoint;
use sake_net_core::inet::outbound::{Distrust, Outbound, SecureOutbound};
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
use super::options::query_a;
use super::query::Asking;
use super::response::Response;
use super::transfer::{Destination, Exchanges, Journey, Pumped};
use super::{Entry, Handles, Hinternet, Node, Timeouts, Wire};

const REPLY: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";

fn started(net: &mut Machine<NetOwner>, exchanges: &mut Exchanges, host: &str, secure: bool) -> bool {
    let target = Destination { host: host.as_bytes().to_vec(), port: 443, secure };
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
    ]
}

proptest! {
    /// TLS の接続は相手の名前を添えて頼み、信じた相手とは平文を運ぶ。
    #[test]
    fn a_secure_request_names_its_server(last in 1u8.., secure: bool) {
        let mut net = online();
        let mut exchanges = Exchanges::default();
        let host = format!("203.0.113.{last}");
        let ready = started(&mut net, &mut exchanges, &host, secure);
        prop_assert!(ready);
        let asked = net.secure_dials();
        let plain = net.dials();
        prop_assert_eq!(asked.len(), usize::from(secure));
        prop_assert_eq!(plain.len(), usize::from(!secure));
        let dialer = match (asked.into_iter().next(), plain.into_iter().next()) {
            (Some((dialer, _, name)), _) => {
                prop_assert_eq!(name, host);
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
        let ready = started(&mut net, &mut exchanges, "203.0.113.7", true);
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
        let ready = started(&mut net, &mut exchanges, &format!("127.0.0.{last}"), true);
        prop_assert!(ready);
        prop_assert_eq!(pumped(&mut net, &mut exchanges, 7), Some(Pumped::Failed(WinError::code::<12029>())));
    }

    /// INTERNET_OPTION_SECURITY_FLAGS は、TLS の返事を受けた要求だけ 0x20000001。
    #[test]
    fn security_flags_follow_a_secure_response(secure: bool, answered: bool) {
        let mut response = Response::new(false);
        response.push(REPLY).map_err(|_| TestCaseError::fail("返事を読めない"))?;
        let response = if answered { response.head().cloned() } else { None };
        let mut handles = Handles::default();
        let node = Node::Request { verb: b"GET".to_vec(), path: b"/".to_vec(), secure, headers: Vec::new(), flags: 0, sent: None, response, moved: None };
        let request = handles.insert(Entry { parent: 0, timeouts: Timeouts::default(), context: 0, node }).map_err(|_| TestCaseError::fail("ハンドル"))?;
        let mut memory: BTreeMap<u32, u8> = (0x1000..0x1010).map(|at| (at, 0)).collect();
        memory.insert(0x1008, 4);
        let asking = Asking { wire: Wire { guest: Guest::sole(&mut memory), handles: &mut handles }, code_page: CodePage::Japanese };
        let answer = query_a(asking, (Hinternet(request), Number(31), WordOut::narrow(Va::new(0x1000)), Va::new(0x1008)));
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(1));
        let word = u32::from_le_bytes(core::array::from_fn(|at| memory.range(0x1000..).nth(at).map(|(_, &byte)| byte).absent(Absent::PastEnd, 0)));
        prop_assert_eq!(word, if secure && answered { 0x2000_0001 } else { 0 });
    }
}

proptest! {
    /// 形の既定のポートは `Host` に書かず、同じハンドルの送り直しは KEEP_CONNECTION が無ければ `Connection: Keep-Alive` を最後に足す。
    #[test]
    fn resent_requests_and_default_ports(secure: bool, resent: bool, keep: bool, port in prop_oneof![Just(80u16), Just(443), 1u16..]) {
        let composed = Composed { verb: b"GET", path: b"/a", headers: &[], agent: b"probe", host: b"localhost", port, body: b"", keep_connection: keep, reload: true, leg: Leg::First, secure, resent };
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
