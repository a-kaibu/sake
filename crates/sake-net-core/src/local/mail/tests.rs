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
