use proptest::prelude::*;
use sake_net_core::inet::attempts::Unreached;

use super::*;
use crate::table::Status;
use crate::tests::files;
use crate::{Answer, Failure, Outbound, Reception, Refusal};

const AWAY: Endpoint = Endpoint { address: [192, 0, 2, 7], port: 80 };
const FROM: Endpoint = Endpoint { address: [198, 51, 100, 2], port: 40000 };

fn refused<T>(refusal: Refusal) -> Answer<T> {
    Err(Failure::Refused(refusal))
}

#[test]
fn a_closed_network_is_unreachable() {
    let mut files = files();
    let fd = files.internet_socket(Status::NONBLOCK, false).unwrap();
    assert_eq!(files.internet_connect(fd, AWAY), refused(Refusal::NetworkUnreachable));
    assert_eq!(files.wire().dials(), vec![]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn a_dial_is_answered_and_carries_bytes(sent in prop::collection::vec(any::<u8>(), 1..200), back in prop::collection::vec(any::<u8>(), 1..200)) {
        let mut files = files();
        files.wire().open(FROM.address);
        let fd = files.internet_socket(Status::NONBLOCK, false).unwrap();
        prop_assert_eq!(files.internet_connect(fd, AWAY), refused(Refusal::InProgress));
        prop_assert!(files.networking());
        prop_assert_eq!(files.internet_send(fd, &sent), refused(Refusal::WouldBlock));
        let mut dials = files.wire().dials();
        prop_assert_eq!(dials.iter().map(|dial| dial.1).collect::<Vec<_>>(), vec![AWAY]);
        prop_assert_eq!(files.wire().dials(), vec![]);
        let remote = files.wire().dialled(dials.remove(0).0, FROM).unwrap().unwrap();
        prop_assert_eq!(files.internet_peer(fd), Ok(AWAY));
        prop_assert_eq!(files.internet_send(fd, &sent), Ok(sent.len()));
        let mut got = vec![0; 256];
        prop_assert_eq!(files.wire().receive(&remote, &mut got), Ok(sent.len()));
        prop_assert_eq!(got.get(..sent.len()), Some(sent.as_slice()));
        prop_assert_eq!(files.wire().send(&remote, &back), Ok(back.len()));
        prop_assert_eq!(files.wire().finish(&remote), Ok(()));
        prop_assert_eq!(files.internet_receive(fd, &mut got, false), Ok(back.len()));
        prop_assert_eq!(got.get(..back.len()), Some(back.as_slice()));
        prop_assert_eq!(files.internet_receive(fd, &mut got, false), Ok(0));
        files.wire().close(remote);
        prop_assert!(!files.networking());
    }

    #[test]
    fn a_failed_dial_is_told(which in 0usize..4) {
        let (why, told) = [
            (Unreached::Refused, Refusal::ConnectionRefused),
            (Unreached::Network, Refusal::NetworkUnreachable),
            (Unreached::Host, Refusal::HostUnreachable),
            (Unreached::TimedOut, Refusal::TimedOut),
        ][which];
        let mut files = files();
        files.wire().open(FROM.address);
        let fd = files.internet_socket(Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_connect(fd, AWAY), refused(Refusal::WouldBlock));
        for (dialer, _) in files.wire().dials() {
            files.wire().unreached(dialer, why);
        }
        prop_assert_eq!(files.internet_connect(fd, AWAY), refused(told));
        prop_assert!(!files.networking());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn datagrams_leave_the_machine_through_the_caller(sent in prop::collection::vec(any::<u8>(), 0..200), back in prop::collection::vec(any::<u8>(), 0..200), connected: bool) {
        let mut files = files();
        files.wire().open(FROM.address);
        let fd = files.datagram_socket(Status::NONBLOCK, false).unwrap();
        if connected {
            prop_assert_eq!(files.datagram_connect(fd, Some(AWAY)), Ok(()));
            prop_assert_eq!(files.internet_endpoint(fd).map(|local| local.address), Some(FROM.address));
        }
        prop_assert_eq!(files.datagram_send(fd, (!connected).then_some(AWAY), &sent), Ok(()));
        let letters = files.wire().letters();
        prop_assert_eq!(letters.iter().map(|letter| (letter.to, letter.connected, letter.data.clone())).collect::<Vec<_>>(), vec![(AWAY, connected, sent)]);
        let sender = letters.first().unwrap().sender;
        prop_assert!(files.wire().listening(sender) && files.networking());
        files.wire().deliver(sender, FROM, &back);
        files.wire().deliver(sender, AWAY, &back);
        // (相手を決めたソケットは、相手からだけ受ける)
        let mut got = vec![0; 256];
        let how = Reception { keep: false, dontwait: true };
        let from = files.datagram_receive(fd, &mut got, how).unwrap().from;
        prop_assert_eq!(from, Some(if connected { AWAY } else { FROM }));
        files.wire().bounce(sender, Unreached::Refused);
        prop_assert_eq!(files.datagram_send(fd, Some(AWAY), &back), refused(Refusal::ConnectionRefused));
        prop_assert_eq!(files.close(fd), Ok(()));
        prop_assert!(!files.wire().listening(sender) && !files.networking());
    }

    #[test]
    fn a_loopback_source_stays_inside(port in 1u16..) {
        let mut files = files();
        files.wire().open(FROM.address);
        let fd = files.datagram_socket(Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_bind(fd, Endpoint { address: [127, 0, 0, 1], port: port.max(1024) }), Ok(()));
        prop_assert_eq!(files.datagram_send(fd, Some(AWAY), b"x"), refused(Refusal::Invalid));
        prop_assert_eq!(files.datagram_connect(fd, Some(AWAY)), refused(Refusal::Invalid));
    }
}
