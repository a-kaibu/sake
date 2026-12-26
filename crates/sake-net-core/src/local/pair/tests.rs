use proptest::prelude::*;

use super::*;
use crate::local::Trouble;

fn joined() -> Pairs {
    let mut pairs = Pairs::new();
    pairs.join(Ends { first: 1, second: 2 }, Shut::default());
    pairs
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn what_is_sent_arrives_in_order(sent in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..200), 0..8), room in 1usize..300) {
        let mut pairs = joined();
        for data in &sent {
            prop_assert_eq!(pairs.send(1, data), Ok(()));
        }
        let all = sent.concat();
        prop_assert_eq!(pairs.waiting(2), Some(all.len()));
        let mut got: Vec<u8> = Vec::new();
        let mut out = vec![0; room];
        while got.len() < all.len() {
            let count = pairs.take(2, &mut out);
            prop_assert_eq!(count, Ok(room.min(all.len().saturating_sub(got.len()))));
            got.extend(out.iter().take(count.unwrap_or_default()));
        }
        prop_assert_eq!(got, all);
        prop_assert_eq!(pairs.look(2, &mut out), Err(Trouble::WouldBlock));
    }
}

#[test]
fn a_closed_peer_is_reported_once() {
    let mut pairs = joined();
    assert_eq!(pairs.send(1, b"unread"), Ok(()));
    assert_eq!(pairs.send(2, b"kept"), Ok(()));
    assert_eq!(pairs.unsent(1), Err(Trouble::Unmeasured));
    pairs.leave(2, Some(b"gone".to_vec()));
    assert_eq!(pairs.peer_name(1, |_| None), Some(b"gone".to_vec()));
    assert_eq!(pairs.send(1, b"late"), Err(Trouble::NoReader));
    let mut out = [0; 16];
    assert_eq!(pairs.take(1, &mut out), Ok(4));
    assert_eq!(pairs.ready(1).map(|ready| (ready.ended, ready.unread)), Ok((true, true)));
    assert_eq!(pairs.take(1, &mut out), Err(Trouble::ConnectionReset));
    assert_eq!(pairs.take(1, &mut out), Ok(0));
}

#[test]
fn a_reset_is_taken_once() {
    let mut pairs = joined();
    assert!(!pairs.fault(1));
    assert_eq!(pairs.send(1, b"unread"), Ok(()));
    pairs.leave(2, None);
    assert!(pairs.fault(1));
    assert!(!pairs.fault(1));
    assert_eq!(pairs.take(1, &mut [0]), Ok(0));
}

#[test]
fn a_queue_near_the_limit_is_not_answered() {
    let mut pairs = joined();
    assert_eq!(pairs.send(1, &vec![0; 40_000]), Ok(()));
    assert_eq!(pairs.ready(1), Err(Trouble::Unmeasured));
    assert_eq!(pairs.send(1, &vec![0; 100_000]), Err(Trouble::Unmeasured));
}

#[test]
fn a_shut_direction_stays_shut() {
    let mut pairs = joined();
    assert_eq!(pairs.send(1, b"kept"), Ok(()));
    assert_eq!(pairs.shutdown(1, Shut { read: false, write: true }), Ok(()));
    assert_eq!(pairs.send(1, b"x"), Err(Trouble::NoReader));
    let mut out = [0; 8];
    assert_eq!(pairs.peek(2, &mut out), Ok(4));
    assert_eq!(pairs.take(2, &mut out), Ok(4));
    assert_eq!(pairs.take(2, &mut out), Ok(0));
    assert_eq!(pairs.send(2, b"back"), Ok(()));
    assert_eq!(pairs.take(1, &mut out), Ok(4));
}
