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

use crate::local::SocketLink;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_parted_end_tells_its_peer(
        to_second in prop::collection::vec(any::<u8>(), 0..20),
        to_first in prop::collection::vec(any::<u8>(), 0..20),
        name in prop::option::of(prop::collection::vec(any::<u8>(), 0..8)),
        live in prop::collection::vec(any::<u8>(), 1..8),
        abandoned in any::<bool>(),
    ) {
        let mut pairs = joined();
        prop_assert_eq!(pairs.send(1, &to_second), Ok(()));
        prop_assert_eq!(pairs.send(2, &to_first), Ok(()));
        prop_assert_eq!(pairs.link(1), SocketLink::Joined);
        prop_assert_eq!(pairs.link(3), SocketLink::Alone);
        prop_assert_eq!(pairs.peer_name(1, |id| (id == 2).then(|| live.clone())), Some(live.clone()));
        prop_assert_eq!(pairs.peer_name(3, |_| None), None);
        prop_assert_eq!(pairs.unsent(1), if to_second.is_empty() { Ok(0) } else { Err(Trouble::Unmeasured) });
        if abandoned {
            pairs.abandon(2, name.clone());
        } else {
            pairs.leave(2, name.clone());
        }
        prop_assert_eq!(pairs.link(1), SocketLink::Cut);
        prop_assert_eq!(pairs.link(2), SocketLink::Alone);
        prop_assert_eq!(pairs.unsent(1), Ok(0));
        prop_assert_eq!(pairs.peer_name(1, |_| Some(live.clone())), Some(name.unwrap_or_default()));
        prop_assert_eq!(pairs.fault(1), abandoned || !to_second.is_empty());
        prop_assert_eq!(pairs.waiting(1), Some(to_first.len()));
    }

    /// 閉じた向きの合わせは、向きごとの「どちらか」。
    #[test]
    fn closed_directions_add_up(a in any::<(bool, bool)>(), b in any::<(bool, bool)>()) {
        let shut = |(read, write)| Shut { read, write };
        let both = shut(a).and(shut(b));
        prop_assert_eq!(both, shut((a.0 || b.0, a.1 || b.1)));
        prop_assert_eq!(both, shut(b).and(shut(a)));
        prop_assert_eq!(both.and(shut(a)), both);
    }
}
