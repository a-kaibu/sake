use sake_net_core::local::Shut;
use proptest::prelude::*;

use super::*;
use crate::{InternetState, Time};
use crate::tests::files;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn a_connection_is_accepted_and_carries_bytes(data in prop::collection::vec(any::<u8>(), 1..300), backlog in 0u32..4, shut_first: bool) {
        let mut files = files();
        let server = files.internet_socket(Status::NONE, false).unwrap();
        let client = files.internet_socket(Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_listen(server, backlog), Ok(()));
        let port = files.internet_endpoint(server).unwrap().port;
        let to = Endpoint { address: ANY, port };
        prop_assert_eq!(files.internet_peer(client), Err(Refusal::NotConnected.into()));
        prop_assert_eq!(files.internet_send(client, &data), Err(Refusal::NoReader.into()));
        prop_assert_eq!(files.internet_accept(server, Status::NONE, false), Err(Refusal::WouldBlock.into()));
        prop_assert_eq!(files.internet_connect(client, to), Ok(()));
        prop_assert_eq!(files.internet_connect(client, to), Err(Refusal::AlreadyConnected.into()));
        let accepted = files.internet_accept(server, Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_peer(client), Ok(Endpoint { address: [127, 0, 0, 1], port }));
        prop_assert_eq!(files.internet_peer(accepted), Ok(files.internet_endpoint(client).unwrap()));
        prop_assert_eq!(files.internet_send(client, &data), Ok(data.len()));
        let mut out = vec![0; data.len()];
        prop_assert_eq!(files.internet_receive(accepted, &mut out, true), Ok(data.len()));
        prop_assert_eq!(files.read(accepted, &mut out), Ok(data.len()));
        prop_assert_eq!(&out, &data);
        prop_assert_eq!(files.write(accepted, &data), Ok(()));
        prop_assert_eq!(files.read(client, &mut out), Ok(data.len()));
        if shut_first {
            prop_assert_eq!(files.internet_shutdown(client, Shut { read: false, write: true }), Ok(()));
            prop_assert_eq!(files.internet_receive(accepted, &mut out, false), Ok(0));
        }
        prop_assert_eq!(files.close(client), Ok(()));
        prop_assert_eq!(files.internet_receive(accepted, &mut out, false), Ok(0));
        // 受け付けられないまま待ち受けを閉じると、相手は切断される。
        let late = files.internet_socket(Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_connect(late, to), Ok(()));
        prop_assert_eq!(files.close(server), Ok(()));
        prop_assert_eq!(files.internet_receive(late, &mut out, false), Err(Refusal::ConnectionReset.into()));
        let refused = files.internet_socket(Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_connect(refused, Endpoint { address: [10, 0, 0, 1], port }), Err(Refusal::NetworkUnreachable.into()));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_addresses_off_the_machine_are_outside(address: [u8; 4], port in 1u16.., open: bool) {
        let mut files = files();
        if open {
            files.wire().open([10, 0, 0, 2]);
        }
        let client = files.internet_socket(Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_outside(client), Ok(false));
        let done = files.internet_connect(client, Endpoint { address, port });
        let off = address != ANY && address[0] != 127;
        prop_assert_eq!(files.internet_outside(client), Ok(off && open), "{:?}", done);
    }

    #[test]
    fn closing_everything_leaves_no_descriptor(sockets in 0usize..8) {
        let mut files = files();
        for _ in 0..sockets {
            files.internet_socket(Status::NONE, false).unwrap();
        }
        prop_assert_eq!(files.close_all(), Ok(()));
        prop_assert_eq!(files.open_between(0..=i32::MAX), Vec::<i32>::new());
    }
}

#[test]
fn a_nonblocking_connection_reports_later() {
    let mut files = files();
    let server = files.internet_socket(Status::NONE, false).unwrap();
    assert_eq!(files.internet_listen(server, 0), Ok(()));
    let to = Endpoint { address: ANY, port: files.internet_endpoint(server).unwrap().port };
    let [first, second, late] = [(); 3].map(|()| files.internet_socket(Status::NONBLOCK, false).unwrap());
    assert_eq!(files.internet_connect(first, to), Err(Refusal::InProgress.into()));
    assert_eq!(files.socket_fault(first), Ok(None));
    assert_eq!(files.internet_connect(first, to), Ok(()));
    assert_eq!(files.internet_connect(first, to), Err(Refusal::AlreadyConnected.into()));
    // 列が一杯の間は途中のまま。
    assert_eq!(files.internet_connect(second, to), Err(Refusal::InProgress.into()));
    assert_eq!(files.internet_connect(second, to), Err(Refusal::AlreadyInProgress.into()));
    assert_eq!(files.internet_send(second, b"a"), Err(Refusal::WouldBlock.into()));
    files.internet_accept(server, Status::NONE, false).unwrap();
    assert_eq!(files.internet_connect(second, to), Ok(()));
    assert_eq!(files.internet_connect(late, to), Err(Refusal::InProgress.into()));
    assert_eq!(files.close(server), Ok(()));
    assert_eq!(files.socket_fault(late), Ok(Some(Refusal::ConnectionRefused)));
    assert_eq!(files.socket_fault(late), Ok(None));
    assert_eq!(files.internet_connect(late, to), Err(Refusal::ConnectionAborted.into()));
    assert_eq!(files.internet_connect(late, to), Err(Refusal::InProgress.into()));
    assert_eq!(files.socket_facts(late).map(|facts| facts.listening), Ok(false));
}

#[test]
fn a_closed_server_port_stays_for_a_minute() {
    let mut files = files();
    let server = files.internet_socket(Status::NONE, false).unwrap();
    assert_eq!(files.internet_listen(server, 1), Ok(()));
    let port = files.internet_endpoint(server).unwrap().port;
    let client = files.internet_socket(Status::NONE, false).unwrap();
    assert_eq!(files.internet_connect(client, Endpoint { address: ANY, port }), Ok(()));
    let accepted = files.internet_accept(server, Status::NONE, false).unwrap();
    for fd in [accepted, client, server] {
        assert_eq!(files.close(fd), Ok(()));
    }
    let rows = files.internet_rows(Transport::Stream);
    assert_eq!(rows.iter().map(|row| (row.state, row.local.port)).collect::<Vec<_>>(), [(InternetState::TimeWait, port)]);
    assert_eq!(files.internet_rows(Transport::Datagram), []);
    let again = files.internet_socket(Status::NONE, false).unwrap();
    let wanted = Endpoint { address: ANY, port };
    assert_eq!(files.internet_bind(again, wanted), Err(Refusal::AddressInUse.into()));
    files.set_now(Time { seconds: 60, nanos: 0 });
    assert_eq!(files.internet_bind(again, wanted), Ok(()));
    assert_eq!(files.set_reuse(again, true), Ok(()));
    assert_eq!(files.socket_facts(again).map(|facts| facts.reuse), Ok(true));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 閉じた向きだけが進まなくなり、相手には受ける向きと送る向きが入れ替わって届く。断られた接続は両方。
    #[test]
    fn halves_follow_shutdown_on_both_ends(read: bool, write: bool) {
        let mut files = files();
        files.rules = crate::Rules::MACOS;
        let server = files.internet_socket(Status::NONE, false).unwrap();
        let client = files.internet_socket(Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_halves(client), Ok(Shut::default()));
        prop_assert_eq!(files.ready(client).map(|ready| (ready.read, ready.write, ready.ended)), Ok((false, false, false)));
        prop_assert_eq!(files.internet_listen(server, 1), Ok(()));
        let to = files.internet_endpoint(server).unwrap();
        prop_assert_eq!(files.internet_connect(client, to), Ok(()));
        let accepted = files.internet_accept(server, Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_shutdown(client, Shut { read, write }), Ok(()));
        prop_assert_eq!(files.internet_halves(client), Ok(Shut { read, write }));
        prop_assert_eq!(files.internet_halves(accepted), Ok(Shut { read: write, write: false }));
        prop_assert_eq!(files.close(server), Ok(()));
        let refused = files.internet_socket(Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_connect(refused, to), Err(Refusal::ConnectionRefused.into()));
        prop_assert_eq!(files.internet_halves(refused), Ok(Shut { read: true, write: true }));
    }
}

/// XNU は、断られた後の connect につながっていると答え、つながっていない送りを ENOTCONN で断る。
#[test]
fn xnu_remembers_a_refused_connection() {
    let mut files = files();
    files.rules = crate::Rules::MACOS;
    let closed = files.internet_socket(Status::NONE, false).unwrap();
    assert_eq!(files.internet_bind(closed, Endpoint { address: [127, 0, 0, 1], port: 0 }), Ok(()));
    let to = files.internet_endpoint(closed).unwrap();
    assert_eq!(files.close(closed), Ok(()));
    let client = files.internet_socket(Status::NONE, false).unwrap();
    assert_eq!(files.internet_send(client, b"a"), Err(Refusal::NotConnected.into()));
    assert_eq!(files.internet_connect(client, to), Err(Refusal::ConnectionRefused.into()));
    assert_eq!(files.internet_connect(client, to), Err(Refusal::AlreadyConnected.into()));
    assert_eq!(files.internet_connect(client, to), Err(Refusal::AlreadyConnected.into()));
    assert_eq!(files.socket_fault(client), Ok(None));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn a_full_sender_is_woken_when_the_peer_reads(chunk in 1000usize..5000) {
        let mut files = files();
        let server = files.internet_socket(Status::NONE, false).unwrap();
        let client = files.internet_socket(Status::NONE, false).unwrap();
        files.internet_listen(server, 1).unwrap();
        let port = files.internet_endpoint(server).unwrap().port;
        files.internet_connect(client, Endpoint { address: ANY, port }).unwrap();
        let accepted = files.internet_accept(server, Status::NONE, false).unwrap();
        let data = vec![0; chunk];
        while files.internet_send(client, &data).is_ok() {}

        // EPOLLOUT を EPOLLET で見張る。書ければ 4。
        let writable = |happening: crate::Happening| if matches!(happening, crate::Happening::Held { ready, .. } if ready.write) { 4 } else { 0 };
        let poll = files.epoll_open(false).unwrap();
        files.epoll_set(crate::Watch { epoll: poll, fd: client }, crate::Interest { events: 0x8000_0004, data: 7 }, writable).unwrap();
        prop_assert_eq!(files.epoll_harvest(poll, 1, writable).unwrap().len(), 0);
        let mut out = vec![0; chunk];
        while files.internet_receive(accepted, &mut out, false).is_ok() {}
        prop_assert_eq!(files.epoll_harvest(poll, 1, writable).unwrap().len(), 1);
    }
}
