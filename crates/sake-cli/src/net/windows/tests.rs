use std::net::{TcpListener, UdpSocket};

use sake::run::{Arguments, Options, Program, Reference, join_arguments};
use sake_host_fake::{Behavior, FakeHost};
use sake_net_core::winsock::resolve::Found;
use sake_testkit::outside::{WINFETCH_SAID, answer_winfetch};
use sake_windows::run_networked;

use super::*;

/// ゲストの引いた名前の番地へつながる。名前は呼ぶ側が引き、引いた番地はこの機械の手元の相手に置き換える。
#[test]
fn a_guest_connects_to_a_looked_up_name() {
    let stream = TcpListener::bind("127.0.0.1:0").unwrap();
    let datagram = UdpSocket::bind("0.0.0.0:0").unwrap();
    let server = stream.local_addr().unwrap();
    let udp = datagram.local_addr().unwrap().port();
    // (経路を引くだけで、何も送らない。文書用の番地 192.0.2.1 は既定の経路に乗る)
    let route = UdpSocket::bind("0.0.0.0:0").unwrap();
    route.connect("192.0.2.1:9").unwrap();
    let own = route.local_addr().unwrap().ip();
    let serving = answer_winfetch(stream, datagram);
    let connect = move |_: SocketAddr| TcpStream::connect(server);
    let resolve: Resolve = |name| match (name, route_address()) {
        ("peer.example.test", Some(std::net::IpAddr::V4(own))) => Found { four: vec![own.octets()], ..Found::default() },
        _ => Found::default(),
    };
    let line = join_arguments(&["peer.example.test".to_owned(), "7".to_owned(), udp.to_string()]);
    let mut host = FakeHost::new(Behavior::default());
    let mut outside = Outside::new(connect, resolve);
    let source = match own {
        std::net::IpAddr::V4(own) => own.octets(),
        std::net::IpAddr::V6(_) => [0; 4],
    };
    let program = Program::from(sake_testkit::WINFETCH).with_arguments(Arguments::new(&line).unwrap());
    let outcome = run_networked(&mut host, &mut Reference, program, Options::default(), (source, &mut outside));
    let out = String::from_utf8_lossy(host.stdout()).replace('\r', "");
    assert_eq!(out, WINFETCH_SAID, "{:?}", outcome.end);
    serving.join().unwrap().unwrap();
}

/// この機械の外向きの番地。
fn route_address() -> Option<std::net::IpAddr> {
    let route = UdpSocket::bind("0.0.0.0:0").ok()?;
    route.connect("192.0.2.1:9").ok()?;
    Some(route.local_addr().ok()?.ip())
}
