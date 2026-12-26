use proptest::prelude::*;
use sake_net_core::inet::attempts::Unreached;

use super::*;
use crate::table::Status;
use crate::tests::files;
use crate::{Failure, Refusal};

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
    assert_eq!(files.wire().dials(), []);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn a_dial_is_answered_and_carries_bytes(sent in prop::collection::vec(any::<u8>(), 1..200), back in prop::collection::vec(any::<u8>(), 1..200)) {
        let mut files = files();
        files.wire().open();
        let fd = files.internet_socket(Status::NONBLOCK, false).unwrap();
        prop_assert_eq!(files.internet_connect(fd, AWAY), refused(Refusal::InProgress));
        prop_assert!(files.networking());
        prop_assert_eq!(files.internet_send(fd, &sent), refused(Refusal::WouldBlock));
        let mut dials = files.wire().dials();
        prop_assert_eq!(dials.iter().map(|dial| dial.to).collect::<Vec<_>>(), vec![AWAY]);
        prop_assert_eq!(files.wire().dials(), vec![]);
        let remote = files.wire().dialled(dials.remove(0).dialer, FROM).unwrap().unwrap();
        prop_assert_eq!(files.internet_peer(fd), Ok(AWAY));
        prop_assert_eq!(files.internet_send(fd, &sent), Ok(sent.len()));
        let mut got = vec![0; 256];
        prop_assert_eq!(files.wire().remote_receive(&remote, &mut got), Ok(sent.len()));
        prop_assert_eq!(got.get(..sent.len()), Some(sent.as_slice()));
        prop_assert_eq!(files.wire().remote_send(&remote, &back), Ok(back.len()));
        prop_assert_eq!(files.wire().remote_finish(&remote), Ok(()));
        prop_assert_eq!(files.internet_receive(fd, &mut got, false), Ok(back.len()));
        prop_assert_eq!(got.get(..back.len()), Some(back.as_slice()));
        prop_assert_eq!(files.internet_receive(fd, &mut got, false), Ok(0));
        files.wire().remote_close(remote);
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
        files.wire().open();
        let fd = files.internet_socket(Status::NONE, false).unwrap();
        prop_assert_eq!(files.internet_connect(fd, AWAY), refused(Refusal::WouldBlock));
        for dial in files.wire().dials() {
            files.wire().unreached(dial.dialer, why);
        }
        prop_assert_eq!(files.internet_connect(fd, AWAY), refused(told));
        prop_assert!(!files.networking());
    }
}
