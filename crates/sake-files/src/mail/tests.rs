use super::*;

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
        assert_eq!(mail.send(1, Some(2), b"abc"), Ok(()));
    }
    assert_eq!(mail.send(1, Some(2), b"abc"), Err(Refusal::WouldBlock.into()));
    let mut out = [0; 2];
    assert_eq!(mail.receive(2, &mut out, true, false), Ok(Received { copied: 2, full: 3, from: Some(1) }));
    for _ in 0..=QUEUE {
        assert_eq!(mail.receive(2, &mut out, false, false), Ok(Received { copied: 2, full: 3, from: Some(1) }));
    }
    assert_eq!(mail.receive(2, &mut out, false, false), Err(Refusal::WouldBlock.into()));
    assert_eq!(mail.connect(1, 2), Ok(()));
    for _ in 0..=QUEUE {
        assert_eq!(mail.send(1, None, b""), Ok(()));
    }
    assert_eq!(mail.ready(1).map(|ready| ready.write), Ok(false));
    assert_eq!(mail.send(1, None, &vec![0; LARGEST + 1]), Err(Refusal::MessageTooLong.into()));
}

#[test]
fn a_closed_peer_refuses_once() {
    let mut mail = two();
    assert_eq!(mail.connect(1, 2), Ok(()));
    mail.close(2, Some(b"two".to_vec()));
    assert_eq!(mail.gone(1), Some(b"two".to_vec()));
    assert_eq!(mail.send(1, None, b"x"), Err(Refusal::ConnectionRefused.into()));
    assert_eq!(mail.send(1, None, b"x"), Err(Refusal::NotConnected.into()));
}

#[test]
fn a_new_peer_discards_what_waited() {
    let mut mail = two();
    mail.open(3);
    assert_eq!(mail.connect(1, 2), Ok(()));
    assert_eq!(mail.connect(2, 1), Ok(()));
    assert_eq!(mail.send(2, None, b"q"), Ok(()));
    assert_eq!(mail.connect(1, 3), Ok(()));
    assert_eq!(mail.receive(1, &mut [0], false, false), Err(Refusal::WouldBlock.into()));
    assert_eq!(mail.send(2, None, b"x"), Err(Refusal::ConnectionReset.into()));
    assert_eq!(mail.send(2, None, b"x"), Err(Refusal::NotPermitted.into()));
}
