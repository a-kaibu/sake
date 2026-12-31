//! 接続を、相手の役の通信の表の上で進める。返事をどう区切って送っても同じ本文を受け取り、接続を使い回す。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_kernel32_core::handles::{NetOwner, SocketKey};
use sake_net_core::inet::{Endpoint, Transport};
use sake_net_core::winsock::Machine;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Operation, Step};

use super::send::{CloseHandle, NetAsk, ReadFile, SendRequestA, Sending};
use super::transfer::{Destination, Exchanges, Goal, Journey, Line, Pumped};
use super::head::Head;
use super::response::Response;
use super::{Entry, Handles, Hinternet, Node, Timeouts, Wire};

const SERVER: Endpoint = Endpoint { address: [127, 0, 0, 1], port: 8080 };
const BUFFER: u32 = 0x1000;
const COUNT: u32 = 0x2000;
/// INTERNET_FLAG_RELOAD。
const RELOAD: u32 = 0x8000_0000;

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn peer(number: u32) -> NetOwner {
    NetOwner::Guest(process(), SocketKey(number))
}

/// クライアントと、待ち受けている相手。
struct World {
    memory: BTreeMap<u32, u8>,
    handles: Handles,
    exchanges: Exchanges,
    net: Machine<NetOwner>,
    now: u64,
    /// 受け付けた接続の数。
    accepted: u32,
    /// 返事の残り。
    reply: Vec<u8>,
    /// 次の要求への返事。
    later: Vec<u8>,
    pieces: Vec<usize>,
    jar: crate::cookie::Jar,
    vault: crate::auth::Vault,
    cache: super::cache::Cache,
}

impl World {
    fn new() -> Option<Self> {
        let mut net: Machine<NetOwner> = Machine::default();
        net.bind(peer(0), Transport::Stream, SERVER).ok()?;
        net.listen(peer(0), Transport::Stream, 4).ok()?;
        let memory = (BUFFER..COUNT.wrapping_add(16)).map(|at| (at, 0)).collect();
        Some(Self { memory, handles: Handles::default(), exchanges: Exchanges::default(), net, now: 0, accepted: 0, reply: Vec::new(), later: Vec::new(), pieces: Vec::new(), jar: crate::cookie::Jar::default(), vault: crate::auth::Vault::default(), cache: super::cache::Cache::default() })
    }

    /// InternetOpen から HttpOpenRequest までのハンドルを作る。
    fn open(&mut self) -> Option<(u32, u32)> {
        let session = self.handles.insert(Entry { parent: 0, timeouts: Timeouts::default(), context: 0, node: Node::Internet { agent: Vec::new(), asynchronous: false } }).ok()?;
        let node = Node::Connect { host: b"127.0.0.1".to_vec(), port: SERVER.port, login: crate::auth::Login::default(), owned: false };
        let connection = self.handles.insert(Entry { parent: session, timeouts: Timeouts::default(), context: 0, node }).ok()?;
        Some((session, connection))
    }

    fn request(&mut self, connection: u32) -> Option<u32> {
        let node = Node::Request { verb: b"GET".to_vec(), path: b"/".to_vec(), secure: false, headers: Vec::new(), flags: RELOAD, security: super::security::Mask::default(), sent: None, response: None, moved: None, login: crate::auth::Login::default(), auth: Box::default(), report: None, revalidating: false };
        self.handles.insert(Entry { parent: connection, timeouts: Timeouts::default(), context: 0, node }).ok()
    }

    /// 相手を一歩進める: 接続を受け、返事の一区切りを送る。
    fn serve(&mut self) {
        if let Ok(accepted) = self.net.accept(peer(0), Transport::Stream) {
            self.accepted = self.accepted.saturating_add(1);
            self.net.adopt(peer(self.accepted), accepted);
        }
        let current = peer(self.accepted);
        let mut request = [0; 4096];
        let asked = self.net.receive(current, &mut request, true).is_ok_and(|length| length > 0);
        if asked && !self.reply.is_empty() {
            let size = self.pieces.pop().absent(Absent::Empty, self.reply.len()).clamp(1, self.reply.len());
            if let Ok(sent) = self.net.send(current, self.reply.get(..size).absent_default(Absent::PastEnd)) {
                self.reply.drain(..sent);
            }
            if self.reply.is_empty() {
                while self.net.receive(current, &mut request, false).is_ok_and(|length| length > 0) {}
                self.reply = core::mem::take(&mut self.later);
            }
        }
    }

    /// 関数を、答えが出るまで相手と交互に進める。
    fn drive<O>(&mut self, args: O::Args) -> Option<u32>
    where
        O: for<'a> Operation<State<'a> = Sending<'a>, Ask = NetAsk>,
    {
        let mut state = self.state();
        let mut step = O::start(state.lend(), args).ok()?;
        for _ in 0..1000 {
            match step {
                Step::Done(answer) => return Some(answer.value),
                Step::Ask(ask, next) => {
                    if matches!(ask, NetAsk::Wait(_)) {
                        self.serve();
                    }
                    state = self.state();
                    step = O::resume(state.lend(), next, ()).ok()?;
                }
            }
        }
        None
    }

    fn state(&mut self) -> Parts<'_> {
        Parts(self)
    }

    fn word(&self, at: u32) -> u32 {
        u32::from_le_bytes(core::array::from_fn(|index| {
            let at = at.wrapping_add(sake_num::len32(index).absent(Absent::OutOfRange, 0));
            self.memory.get(&at).copied().absent(Absent::NotFound, 0)
        }))
    }

    /// 本文を終わりまで読む。
    fn read_all(&mut self, request: u32) -> Option<Vec<u8>> {
        let mut body = Vec::new();
        loop {
            let args = (Hinternet(request), Va::new(BUFFER), Number(5), Va::new(COUNT));
            if self.drive::<ReadFile>(args)? != 1 {
                return None;
            }
            let count = self.word(COUNT);
            if count == 0 {
                return Some(body);
            }
            body.extend((BUFFER..).take(sake_num::host_len(count)).filter_map(|at| self.memory.get(&at).copied()));
        }
    }
}

struct Parts<'w>(&'w mut World);

impl Parts<'_> {
    fn lend(&mut self) -> Sending<'_> {
        let world = &mut *self.0;
        Sending {
            wire: Wire { guest: Guest::sole(&mut world.memory), handles: &mut world.handles },
            exchanges: &mut world.exchanges,
            line: Line { net: &mut world.net, process: process(), now: world.now, changed: false },
            jar: &mut world.jar,
            vault: &mut world.vault,
            cache: &mut world.cache,
            wall: 0,
        }
    }
}

impl World {
    /// 要求の RELOAD を外す。
    fn plain(&mut self, request: u32) {
        if let Some(Entry { node: Node::Request { flags, .. }, .. }) = self.handles.get_mut(request) {
            *flags = 0;
        }
    }
}

fn send(world: &mut World, request: u32, body: &[u8], pieces: Vec<usize>) -> Option<u32> {
    world.reply = [format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes(), body].concat();
    world.pieces = pieces;
    world.drive::<SendRequestA>((Hinternet(request), Va::new(0), Number(0), Va::new(0), Number(0)))
}

#[test]
fn a_challenge_is_answered() {
    let mut world = World::new().expect("world");
    let (_, connection) = world.open().expect("open");
    let login = crate::auth::Login::given(crate::auth::Credentials { user: b"bob".to_vec(), password: b"pw".to_vec() });
    if let Some(Entry { node: Node::Connect { login: held, .. }, .. }) = world.handles.get_mut(connection) {
        *held = login;
    }
    let request = world.request(connection).expect("request");
    world.reply = b"HTTP/1.1 401 Denied\r\nWWW-Authenticate: Basic realm=\"r\"\r\nContent-Length: 2\r\n\r\nno".to_vec();
    world.later = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nyes".to_vec();
    assert_eq!(world.drive::<SendRequestA>((Hinternet(request), Va::new(0), Number(0), Va::new(0), Number(0))), Some(1));
    assert_eq!(world.read_all(request), Some(b"yes".to_vec()));
    let Some(Entry { node: Node::Request { auth, .. }, .. }) = world.handles.get(request) else { panic!("要求が無い") };
    let sent = auth.sent.clone().expect("認証を付けた");
    assert_eq!(sent.credentials.user, b"bob");
    assert!(world.vault.known(&sent.space).is_some_and(|known| known.proven));
    assert_eq!(world.vault.scope(&sent.space.authority, b"/below"), Some(sent.space));
}

proptest! {
    #[test]
    fn a_request_is_sent_and_read(body in prop::collection::vec(any::<u8>(), 0..60), pieces in prop::collection::vec(1..20usize, 0..8)) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let (_, connection) = world.open().ok_or_else(|| TestCaseError::fail("open"))?;
        let request = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
        prop_assert_eq!(send(&mut world, request, &body, pieces), Some(1));
        prop_assert_eq!(world.read_all(request), Some(body));
    }

    #[test]
    fn exchanges_reuse_the_connection(first in prop::collection::vec(any::<u8>(), 0..30), second in prop::collection::vec(any::<u8>(), 0..30), held in any::<bool>()) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let (_, connection) = world.open().ok_or_else(|| TestCaseError::fail("open"))?;
        for body in [first, second] {
            let request = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
            prop_assert_eq!(send(&mut world, request, &body, Vec::new()), Some(1));
            prop_assert_eq!(world.read_all(request), Some(body));
            // 要求が持つ接続は次の要求に使われない
            if held {
                world.exchanges.hold(request);
            }
        }
        prop_assert_eq!(world.accepted, if held { 2 } else { 1 });
    }

    #[test]
    fn a_fresh_answer_is_served_again(body in prop::collection::vec(any::<u8>(), 1..60), pieces in prop::collection::vec(1..20usize, 0..8)) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let (_, connection) = world.open().ok_or_else(|| TestCaseError::fail("open"))?;
        let first = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
        world.plain(first);
        world.reply = [format!("HTTP/1.1 200 OK\r\nCache-Control: max-age=60\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes(), &body].concat();
        world.pieces = pieces;
        prop_assert_eq!(world.drive::<SendRequestA>((Hinternet(first), Va::new(0), Number(0), Va::new(0), Number(0))), Some(1));
        prop_assert_eq!(world.read_all(first), Some(body.clone()));
        let second = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
        world.plain(second);
        world.reply = b"HTTP/1.1 500 No\r\nContent-Length: 0\r\n\r\n".to_vec();
        prop_assert_eq!(world.drive::<SendRequestA>((Hinternet(second), Va::new(0), Number(0), Va::new(0), Number(0))), Some(1));
        prop_assert_eq!(world.read_all(second), Some(body));
        prop_assert_eq!(world.accepted, 1);
    }

    #[test]
    fn a_replayed_answer_needs_no_connection(body in prop::collection::vec(any::<u8>(), 0..60)) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let journey = Journey { session: 4, target: Destination { host: b"nowhere".to_vec(), port: 80, secure: false, ignored: sake_net_core::inet::outbound::Checks::default() }, bytes: Vec::new(), headless: false, timeouts: Timeouts::default() };
        let World { exchanges, net, .. } = &mut world;
        let mut line = Line { net, process: process(), now: 0, changed: false };
        exchanges.replay(&mut line, 8, journey, Response::replayed(Some((Head::simple(), body.clone()))));
        prop_assert_eq!(exchanges.pump(&mut line, 8, Goal::Body(usize::MAX)), Some(Ok(Pumped::Done)));
        prop_assert!(!line.changed);
        let flight = exchanges.flight(8).ok_or_else(|| TestCaseError::fail("flight"))?;
        prop_assert_eq!(flight.take(usize::MAX), body);
        prop_assert!(flight.response.drained());
    }

    #[test]
    fn pumping_twice_answers_the_same(body in prop::collection::vec(any::<u8>(), 0..30), chunked in any::<bool>()) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        world.reply = if chunked {
            [format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n", body.len()).as_bytes(), &body, if body.is_empty() { b"\r\n".as_slice() } else { b"\r\n0\r\n\r\n" }].concat()
        } else {
            [format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes(), &body].concat()
        };
        let journey = Journey { session: 4, target: Destination { host: b"127.0.0.1".to_vec(), port: SERVER.port, secure: false, ignored: sake_net_core::inet::outbound::Checks::default() }, bytes: b"GET / HTTP/1.1\r\n\r\n".to_vec(), headless: false, timeouts: Timeouts::default() };
        let World { exchanges, net, .. } = &mut world;
        let started = exchanges.start(&mut Line { net, process: process(), now: 0, changed: false }, 8, journey);
        prop_assert!(started);
        let mut answers = Vec::new();
        for _ in 0..20 {
            let World { exchanges, net, .. } = &mut world;
            let pumped = exchanges.pump(&mut Line { net, process: process(), now: 0, changed: false }, 8, Goal::Body(usize::MAX)).and_then(Result::ok);
            answers.extend(pumped);
            if pumped == Some(Pumped::Done) {
                break;
            }
            world.serve();
        }
        prop_assert_eq!(answers.last(), Some(&Pumped::Done));
        let World { exchanges, net, .. } = &mut world;
        let mut line = Line { net, process: process(), now: 0, changed: false };
        prop_assert_eq!(exchanges.pump(&mut line, 8, Goal::Head), Some(Ok(Pumped::Done)));
        let flight = exchanges.flight(8).ok_or_else(|| TestCaseError::fail("flight"))?;
        prop_assert_eq!(flight.response.chunked(), chunked);
        prop_assert_eq!(flight.response.take(usize::MAX), body);
        exchanges.drop_flight(&mut line, 8);
        exchanges.drop_session(&mut line, 4);
        prop_assert!(exchanges.flight(8).is_none());
    }

    #[test]
    fn a_redirect_is_followed(status in prop::sample::select(vec![300u16, 301, 302, 303, 307, 308]), name in "[a-z]{1,6}", first in prop::collection::vec(any::<u8>(), 0..20), second in prop::collection::vec(any::<u8>(), 0..30), pieces in prop::collection::vec(1..20usize, 0..8)) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let (_, connection) = world.open().ok_or_else(|| TestCaseError::fail("open"))?;
        let request = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
        world.reply = [format!("HTTP/1.1 {status} Moved\r\nLocation: {name}\r\nContent-Length: {}\r\n\r\n", first.len()).as_bytes(), &first].concat();
        world.later = [format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", second.len()).as_bytes(), &second].concat();
        world.pieces = pieces;
        prop_assert_eq!(world.drive::<SendRequestA>((Hinternet(request), Va::new(0), Number(0), Va::new(0), Number(0))), Some(1));
        prop_assert_eq!(world.read_all(request), Some(second));
        let path = match world.handles.get(request) {
            Some(Entry { node: Node::Request { path, .. }, .. }) => path.clone(),
            _ => Vec::new(),
        };
        prop_assert_eq!(&path, &format!("/{name}").into_bytes());
        // 同じ要求の送り直しは、行き先へ直に送って接続を使い回す
        prop_assert_eq!(send(&mut world, request, &path, Vec::new()), Some(1));
        prop_assert_eq!(world.read_all(request), Some(path));
        let sent = match world.handles.get(request) {
            Some(Entry { node: Node::Request { sent: Some(sent), .. }, .. }) => sent.clone(),
            _ => Vec::new(),
        };
        let line = ["GET /", name.as_str(), " HTTP/1.1\r\n"].concat();
        prop_assert!(sent.starts_with(line.as_bytes()));
        prop_assert!(sent.ends_with(b"Connection: Keep-Alive\r\n\r\n"));
        prop_assert_eq!(world.accepted, 1);
    }

    #[test]
    fn a_redirect_without_location_fails(body in prop::collection::vec(any::<u8>(), 0..20)) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let (_, connection) = world.open().ok_or_else(|| TestCaseError::fail("open"))?;
        let request = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
        world.reply = [format!("HTTP/1.1 302 Moved\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes(), &body].concat();
        prop_assert_eq!(world.drive::<SendRequestA>((Hinternet(request), Va::new(0), Number(0), Va::new(0), Number(0))), Some(0));
    }

    #[test]
    fn closing_drops_the_connections(body in prop::collection::vec(any::<u8>(), 1..30), read in any::<bool>()) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let (session, connection) = world.open().ok_or_else(|| TestCaseError::fail("open"))?;
        let request = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
        prop_assert_eq!(send(&mut world, request, &body, Vec::new()), Some(1));
        if read {
            prop_assert_eq!(world.read_all(request), Some(body));
        }
        prop_assert_eq!(world.drive::<CloseHandle>((Hinternet(session),)), Some(1));
        let mut rest = [0; 8];
        prop_assert!(world.net.receive(peer(1), &mut rest, false).is_ok_and(|length| length == 0) || world.net.receive(peer(1), &mut rest, false).is_err());
    }
}
