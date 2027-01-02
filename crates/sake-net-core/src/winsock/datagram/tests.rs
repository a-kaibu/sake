use proptest::prelude::*;

use super::{EMPTIES, FAILURES, Front, LARGEST, ROOM};
use crate::inet::{Endpoint, Transport};
use crate::winsock::stream::How;
use crate::winsock::{Denied, Machine};
use super::Unreachables;

const LOOPBACK: [u8; 4] = [127, 0, 0, 1];
/// 誰も持たない port。
const NOWHERE: Endpoint = Endpoint { address: LOOPBACK, port: 9 };

/// `owner` のソケットを 127.0.0.1 の空いた port に持たせる。
fn bound(machine: &mut Machine<u8>, owner: u8) -> Endpoint {
    machine.bind(owner, Transport::Datagram, Endpoint { address: LOOPBACK, port: 0 }).unwrap();
    machine.name(owner).unwrap()
}

/// 受け口の中身を、読み切るまで取り出す。
fn drained(machine: &mut Machine<u8>, owner: u8) -> Vec<(Endpoint, Option<Vec<u8>>)> {
    let mut read = Vec::new();
    loop {
        read.push(match machine.datagram_front(owner) {
            Ok(Front::Data { from, bytes }) => (from, Some(bytes.to_vec())),
            Ok(Front::Failed { to }) => (to, None),
            Err(_) => return read,
        });
        machine.datagram_consume(owner);
    }
}

proptest! {
    #[test]
    fn a_datagram_is_delivered_or_reported(sends in prop::collection::vec((any::<bool>(), prop::collection::vec(any::<u8>(), 0..40)), 0..20)) {
        let mut machine = Machine::default();
        let (to, from) = (bound(&mut machine, 1), bound(&mut machine, 2));
        let mut arrived = Vec::new();
        let mut failed = Vec::new();
        for (there, data) in sends {
            prop_assert_eq!(machine.datagram_send(2, Some(if there { to } else { NOWHERE }), &data), Ok(data.len()));
            if there {
                arrived.push((from, Some(data)));
            } else {
                failed.push((NOWHERE, None));
            }
        }
        let total = arrived.iter().filter_map(|(_, data)| data.as_ref()).map(Vec::len).fold(0, usize::saturating_add);
        let told = if total == 0 && !arrived.is_empty() { 1 } else { total };
        prop_assert_eq!(machine.datagram_available(1), told);
        prop_assert_eq!(drained(&mut machine, 1), arrived);
        prop_assert_eq!(drained(&mut machine, 2), failed);
    }

    #[test]
    fn a_connected_socket_hears_only_its_peer(data in prop::collection::vec(any::<u8>(), 0..40)) {
        let mut machine = Machine::default();
        let (mine, peer) = (bound(&mut machine, 1), bound(&mut machine, 2));
        bound(&mut machine, 3);
        prop_assert_eq!(machine.datagram_connect(1, peer), Ok(()));
        prop_assert_eq!(machine.datagram_peer(1), Some(peer));
        prop_assert_eq!(machine.datagram_send(3, Some(mine), &data), Ok(data.len()));
        prop_assert_eq!(machine.datagram_send(2, Some(mine), &data), Ok(data.len()));
        prop_assert_eq!(drained(&mut machine, 1), vec![(peer, Some(data))]);
        prop_assert_eq!(drained(&mut machine, 3), Vec::new());
    }

    #[test]
    fn a_shut_direction_stays_shut(hows in prop::collection::vec(0u32..3, 1..6)) {
        let mut machine = Machine::default();
        let to = bound(&mut machine, 1);
        let (mut deaf, mut mute) = (false, false);
        for how in hows {
            let how = How::of(how).unwrap();
            deaf |= how != How::Send;
            mute |= how != How::Receive;
            machine.datagram_shutdown(1, how);
            prop_assert_eq!(machine.datagram_front(1), Err(if deaf { Denied::Shutdown } else { Denied::WouldBlock }));
            prop_assert_eq!(machine.datagram_send(1, Some(to), &[]).is_err(), mute);
            machine.datagram_consume(1);
        }
    }
}

/// 受け口の上限: 長さごとに積める数は実機 (guest/winudprules.golden) と同じ。
#[test]
fn a_mailbox_holds_what_windows_holds() {
    for (size, sent, kept) in [(0, 2000, EMPTIES), (100, 1400, 1311), (1000, 200, 132), (40_000, 10, 4), (LARGEST, 10, 3)] {
        let mut machine = Machine::default();
        let to = bound(&mut machine, 1);
        let data = vec![0; size];
        for _ in 0..sent {
            machine.datagram_send(2, Some(to), &data).unwrap();
        }
        let told = if size == 0 { 1 } else { kept.saturating_mul(size).min(ROOM) };
        assert_eq!(machine.datagram_available(1), told, "{size}");
        assert_eq!(drained(&mut machine, 1).len(), kept, "{size}");
    }
    assert_eq!(ROOM, 131_072);
}

#[test]
fn failures_pile_up_to_a_limit() {
    let mut machine = Machine::default();
    for _ in 0..500 {
        machine.datagram_send(1, Some(NOWHERE), &[0]).unwrap();
    }
    assert_eq!(drained(&mut machine, 1).len(), FAILURES);
}

/// 送りと `connect` が断る宛先と長さ。
#[test]
fn an_address_outside_is_refused() {
    for (address, denied) in [
        ([0, 0, 0, 0], Denied::AddressNotAvailable),
        ([255, 255, 255, 255], Denied::Forbidden),
        ([10, 0, 0, 1], Denied::NetworkUnreachable),
        ([224, 0, 0, 1], Denied::NetworkUnreachable),
    ] {
        let mut machine = Machine::default();
        let to = Endpoint { address, port: 9 };
        assert_eq!(machine.datagram_send(1, Some(to), &[0]), Err(denied));
        assert_eq!(machine.datagram_connect(1, to), Err(denied));
        assert_eq!(machine.datagram_peer(1), None);
    }
    let mut machine = Machine::<u8>::default();
    assert_eq!(machine.datagram_send(1, Some(NOWHERE), &vec![0; LARGEST + 1]), Err(Denied::MessageTooLong));
    assert_eq!(machine.datagram_send(1, None, &[0]), Err(Denied::NotConnected));
}

proptest! {
    /// 知らせを受けない間、誰もいない宛先へ何度送っても受け口には何も並ばない。
    #[test]
    fn ignored_reports_never_queue(sends in 0..8_usize) {
        let mut machine = Machine::<u8>::default();
        machine.datagram_unreachables(1, Unreachables::Ignored);
        for _ in 0..sends {
            let sent = machine.datagram_send(1, Some(Endpoint { address: [127, 0, 0, 1], port: 9 }), b"x");
            prop_assert_eq!(sent, Ok(1));
        }
        prop_assert_eq!(machine.datagram_available(1), 0);
    }
}
