use super::*;
use crate::local::Trouble;

fn two() -> Mail {
    let mut mail = Mail::new();
    mail.open(1);
    mail.open(2);
    mail
}

#[test]
fn letters_arrive_one_by_one() {
    let mut mail = two();
    for _ in 0..=QUEUE {
        assert_eq!(mail.send(Route { from: 1, to: Some(2) }, b"abc"), Ok(()));
    }
    assert_eq!(mail.send(Route { from: 1, to: Some(2) }, b"abc"), Err(Trouble::WouldBlock));
    let mut out = [0; 2];
    assert_eq!(mail.receive(2, &mut out, Taking { keep: true, waits: false }), Ok(Received { copied: 2, full: 3, from: Some(1) }));
    for _ in 0..=QUEUE {
        assert_eq!(mail.receive(2, &mut out, Taking { keep: false, waits: false }), Ok(Received { copied: 2, full: 3, from: Some(1) }));
    }
    assert_eq!(mail.receive(2, &mut out, Taking { keep: false, waits: false }), Err(Trouble::WouldBlock));
    assert_eq!(mail.connect(Peering { from: 1, to: 2 }), Ok(()));
    for _ in 0..=QUEUE {
        assert_eq!(mail.send(Route { from: 1, to: None }, b""), Ok(()));
    }
    assert_eq!(mail.ready(1).map(|ready| ready.write), Ok(false));
    assert_eq!(mail.send(Route { from: 1, to: None }, &vec![0; LARGEST + 1]), Err(Trouble::MessageTooLong));
}

#[test]
fn a_closed_peer_refuses_once() {
    let mut mail = two();
    assert_eq!(mail.connect(Peering { from: 1, to: 2 }), Ok(()));
    mail.close(2, Some(b"two".to_vec()));
    assert_eq!(mail.gone(1), Some(b"two".to_vec()));
    assert_eq!(mail.send(Route { from: 1, to: None }, b"x"), Err(Trouble::ConnectionRefused));
    assert_eq!(mail.send(Route { from: 1, to: None }, b"x"), Err(Trouble::NotConnected));
}

#[test]
fn a_new_peer_discards_what_waited() {
    let mut mail = two();
    mail.open(3);
    assert_eq!(mail.connect(Peering { from: 1, to: 2 }), Ok(()));
    assert_eq!(mail.connect(Peering { from: 2, to: 1 }), Ok(()));
    assert_eq!(mail.send(Route { from: 2, to: None }, b"q"), Ok(()));
    assert_eq!(mail.connect(Peering { from: 1, to: 3 }), Ok(()));
    assert_eq!(mail.receive(1, &mut [0], Taking { keep: false, waits: false }), Err(Trouble::WouldBlock));
    assert_eq!(mail.send(Route { from: 2, to: None }, b"x"), Err(Trouble::ConnectionReset));
    assert_eq!(mail.send(Route { from: 2, to: None }, b"x"), Err(Trouble::NotPermitted));
}

use proptest::prelude::*;

/// 送り手 1 と 3 が 2 へ送る順。
fn letters() -> impl Strategy<Value = Vec<(u64, Vec<u8>)>> {
    prop::collection::vec((prop_oneof![Just(1u64), Just(3)], prop::collection::vec(any::<u8>(), 0..20)), 0..10)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_queue_keeps_order_and_names_its_senders(sent in letters(), room in 0usize..24, name in prop::collection::vec(any::<u8>(), 1..8)) {
        let mut mail = two();
        mail.open(3);
        for (from, data) in &sent {
            prop_assert_eq!(mail.send(Route { from: *from, to: Some(2) }, data), Ok(()));
        }
        let mine = sent.iter().any(|(from, _)| *from == 1);
        prop_assert_eq!(mail.unsent(1), if mine { Err(Trouble::Unmeasured) } else { Ok(0) });
        prop_assert_eq!(mail.sender_gone(2), None);
        mail.close(1, Some(name.clone()));
        for (from, data) in &sent {
            let gone = (*from == 1).then(|| name.clone());
            prop_assert_eq!(mail.sender_gone(2), gone);
            let mut out = vec![0; room];
            let copied = room.min(data.len());
            let got = Received { copied, full: data.len(), from: Some(*from) };
            prop_assert_eq!(mail.receive(2, &mut out, Taking { keep: true, waits: false }), Ok(got));
            prop_assert_eq!(mail.receive(2, &mut out, Taking { keep: false, waits: false }), Ok(got));
            prop_assert_eq!(out.get(..copied), data.get(..copied));
        }
        prop_assert_eq!(mail.receive(2, &mut [0], Taking { keep: false, waits: false }), Err(Trouble::WouldBlock));
    }

    #[test]
    fn peers_are_counted_and_forgotten(turns in prop::collection::vec((1u64..4, prop::option::of(1u64..4)), 0..12), name in prop::collection::vec(any::<u8>(), 1..8)) {
        let mut mail = two();
        mail.open(3);
        let mut peers: [Option<u64>; 3] = [None; 3];
        let mut established = [false; 3];
        for (from, to) in turns {
            let slot = usize::try_from(from).unwrap_or_default().saturating_sub(1);
            if let Some(to) = to {
                let other = usize::try_from(to).unwrap_or_default().saturating_sub(1);
                let answer = mail.connect(Peering { from, to });
                if peers.get(other).copied().flatten().is_some_and(|peer| peer != from) {
                    prop_assert_eq!(answer, Err(Trouble::NotPermitted));
                    continue;
                }
                prop_assert_eq!(answer, Ok(()));
                if let Some(flag) = established.get_mut(other) {
                    *flag = true;
                }
            } else {
                prop_assert_eq!(mail.disconnect(from), Ok(()));
            }
            if let (Some(peer), Some(flag)) = (peers.get_mut(slot), established.get_mut(slot)) {
                *peer = to;
                *flag = to.is_some();
            }
        }
        for (id, flag) in (1u64..4).zip(established) {
            let count = peers.iter().filter(|peer| **peer == Some(id)).count();
            prop_assert_eq!(mail.referred(id), Some((count, flag)));
            prop_assert_eq!(mail.gone(id), Some(Vec::new()));
        }
        mail.close(2, Some(name.clone()));
        for (id, peer) in (1u64..4).zip(peers) {
            if id != 2 {
                prop_assert_eq!(mail.gone(id), Some(if peer == Some(2) { name.clone() } else { Vec::new() }));
            }
        }
        prop_assert_eq!(mail.referred(2), None);
        prop_assert_eq!(mail.gone(2), None);
    }
}
