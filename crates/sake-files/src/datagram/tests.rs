use proptest::prelude::*;

use super::*;
use crate::tests::files;
use crate::{SocketKind, Status};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn datagrams_reach_the_bound_socket(data in prop::collection::vec(any::<u8>(), 0..300), room in 0usize..300) {
        let mut files = files();
        let server = files.datagram_socket(Status::NONE, false).unwrap();
        let client = files.datagram_socket(Status::NONE, false).unwrap();
        prop_assert_eq!(files.socket_kind(client), Ok(SocketKind::Datagram));
        prop_assert_eq!(files.datagram_send(client, None, &data), Err(Refusal::NoDestination.into()));
        prop_assert_eq!(files.internet_bind(server, Endpoint { address: LOOPBACK, port: 5000 }), Ok(()));
        prop_assert_eq!(files.datagram_send(client, Some(Endpoint { address: ANY, port: 5000 }), &data), Ok(()));
        let mut out = vec![0; room];
        let got = files.datagram_receive(server, &mut out, Reception::default()).unwrap();
        prop_assert_eq!((got.copied, got.length), (room.min(data.len()), data.len()));
        prop_assert_eq!(got.from.map(|from| from.port), files.internet_endpoint(client).map(|mine| mine.port));
        // 相手を決めた先に port が無ければ、次に失敗を知る。
        prop_assert_eq!(files.datagram_connect(client, Some(Endpoint { address: LOOPBACK, port: 6000 })), Ok(()));
        prop_assert_eq!(files.datagram_send(client, None, &data), Ok(()));
        prop_assert_eq!(files.datagram_receive(client, &mut out, Reception::default()), Err(Refusal::ConnectionRefused.into()));
        prop_assert_eq!(files.datagram_receive(client, &mut out, Reception::default()), Err(Refusal::WouldBlock.into()));
        prop_assert_eq!(files.datagram_connect(client, None), Ok(()));
        prop_assert_eq!(files.internet_endpoint(client).map(|mine| mine.port), Some(0));
        prop_assert_eq!(files.datagram_shutdown(client, Shut { read: true, write: true }), Err(Refusal::NotConnected.into()));
        prop_assert_eq!(files.datagram_send(client, Some(Endpoint { address: LOOPBACK, port: 5000 }), &data), Err(Refusal::NoReader.into()));
        prop_assert_eq!(files.datagram_receive(client, &mut out, Reception::default()).map(|got| got.length), Ok(0));
    }
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(32))]

    // 知らせを頼んだソケットは、相手を決めなくても届かなかったことを受ける。
    #[test]
    fn reports_reach_an_unconnected_socket(port in 1024u16.., reports: bool) {
        let mut files = crate::tests::files();
        let fd = files.datagram_socket(crate::table::Status::NONBLOCK, false).unwrap();
        files.set_reports(fd, reports).unwrap();
        proptest::prop_assert_eq!(files.socket_facts(fd).map(|facts| facts.reports), Ok(reports));
        files.datagram_send(fd, Some(super::Endpoint { address: [127, 0, 0, 1], port }), b"x").unwrap();
        let told = files.socket_fault(fd).unwrap();
        // (送り元の port が宛先と同じなら、自分に届く)
        let own = files.internet_endpoint(fd).is_some_and(|local| local.port == port);
        proptest::prop_assert_eq!(told, (reports && !own).then_some(crate::Refusal::ConnectionRefused));
    }
}
