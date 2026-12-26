use proptest::prelude::*;

use super::*;

fn joined() -> Streams {
    let mut streams = Streams::new();
    streams.join(Ends { first: 1, second: 2 });
    streams
}

const BOTH: Shut = Shut { read: true, write: true };

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn what_is_sent_arrives_in_order(sent in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..200), 0..8), room in 1usize..300) {
        let mut streams = joined();
        for data in &sent {
            prop_assert_eq!(streams.send(1, data), Ok(data.len()));
        }
        let all = sent.concat();
        prop_assert_eq!(streams.waiting(2), all.len());
        let mut got: Vec<u8> = Vec::new();
        let mut out = vec![0; room];
        while got.len() < all.len() {
            let peeked = streams.peek(2, &mut out);
            let count = streams.take(2, &mut out);
            prop_assert_eq!(peeked, count);
            prop_assert_eq!(count, Ok(room.min(all.len().saturating_sub(got.len()))));
            got.extend(out.iter().take(count.unwrap_or_default()));
        }
        prop_assert_eq!(got, all);
        prop_assert_eq!(streams.take(2, &mut out), Err(Trouble::WouldBlock));
    }

    #[test]
    fn a_closed_peer_takes_one_more_send(data in prop::collection::vec(any::<u8>(), 1..50)) {
        let mut streams = joined();
        prop_assert_eq!(streams.refused_by(1), None);
        prop_assert_eq!(streams.halves(1), Shut::default());
        streams.close(2);
        prop_assert_eq!(streams.halves(1), Shut { read: true, write: false });
        prop_assert_eq!(streams.refused_by(1), None);
        prop_assert_eq!(streams.ready(1).map(|ready| (ready.read, ready.write, ready.ended, ready.unread, ready.shut)), Ok((true, true, false, false, true)));
        prop_assert!(streams.named(1));
        prop_assert_eq!(streams.send(1, &data), Ok(data.len()));
        prop_assert!(!streams.named(1));
        prop_assert_eq!(streams.refused_by(1), Some(2));
        prop_assert_eq!(streams.ready(1).map(|ready| (ready.ended, ready.unread)), Ok((true, true)));
        prop_assert_eq!(streams.take(1, &mut [0]), Ok(0));
        prop_assert_eq!(streams.send(1, &data), Err(Trouble::NoReader));
    }
}

#[test]
fn closing_with_unread_data_resets() {
    for reading in [false, true] {
        let mut streams = joined();
        assert_eq!(streams.send(1, b"unread"), Ok(6));
        streams.close(2);
        assert_eq!(streams.ready(1).map(|ready| (ready.ended, ready.unread)), Ok((true, true)));
        let mut out = [0; 4];
        if reading {
            assert_eq!(streams.take(1, &mut out), Err(Trouble::ConnectionReset));
            assert_eq!(streams.send(1, b"x"), Err(Trouble::NoReader));
        } else {
            assert_eq!(streams.send(1, b"x"), Err(Trouble::ConnectionReset));
        }
        assert_eq!(streams.take(1, &mut out), Ok(0));
    }
}

#[test]
fn a_shut_reader_still_receives() {
    let mut streams = joined();
    assert_eq!(streams.shutdown(1, Shut { read: true, write: false }), Ok(()));
    let mut out = [0; 8];
    assert_eq!(streams.take(1, &mut out), Ok(0));
    assert_eq!(streams.send(2, b"abc"), Ok(3));
    assert_eq!(streams.take(1, &mut out), Ok(3));
    assert_eq!(streams.shutdown(2, Shut { read: false, write: true }), Ok(()));
    assert_eq!(streams.send(2, b"abc"), Err(Trouble::NoReader));
    assert_eq!(streams.send(1, b"z"), Ok(1));
    assert!(streams.named(1));
    assert_eq!(streams.shutdown(1, BOTH), Ok(()));
    assert_eq!(streams.ready(1).map(|ready| (ready.read, ready.write, ready.ended, ready.unread, ready.shut)), Ok((true, true, true, false, true)));
    assert!(!streams.named(1));
    assert!(!streams.named(2));
}

#[test]
fn a_full_queue_stops_the_sender() {
    let mut streams = joined();
    assert_eq!(streams.send(1, &vec![7; CAPACITY + 10]), Ok(CAPACITY));
    assert_eq!(streams.send(1, b"x"), Err(Trouble::WouldBlock));
    assert_eq!(streams.ready(1).map(|ready| ready.write), Ok(false));
    assert_eq!(streams.take(2, &mut [0; 100]), Ok(100));
    assert_eq!(streams.send(1, &[1; 200]), Ok(100));
    assert!(streams.holds(1) && !streams.holds(3));
}

#[test]
fn an_abandoned_end_resets_even_without_data() {
    let mut streams = joined();
    streams.abort(2);
    assert!(!streams.holds(2));
    assert_eq!(streams.take(1, &mut [0]), Err(Trouble::ConnectionReset));
    assert_eq!(streams.take(1, &mut [0]), Ok(0));
}

proptest! {
    #[test]
    fn a_pending_failure_is_taken_once(unread: bool) {
        let mut streams = joined();
        if unread {
            streams.abort(2);
            prop_assert_eq!(streams.fault(1), Some(Trouble::ConnectionReset));
        } else {
            streams.close(2);
            prop_assert_eq!(streams.fault(1), None);
            prop_assert_eq!(streams.send(1, b"a"), Ok(1));
            prop_assert_eq!(streams.fault(1), Some(Trouble::NoReader));
        }
        prop_assert_eq!(streams.fault(1), None);
    }
}

proptest! {
    #[test]
    fn only_the_side_that_closed_first_lingers(unread: bool, shut_first: bool) {
        let mut streams = joined();
        if unread {
            prop_assert_eq!(streams.send(2, b"a"), Ok(1));
        }
        if shut_first {
            prop_assert_eq!(streams.shutdown(1, Shut { read: false, write: true }), Ok(()));
        }
        let told = if unread { Arrived::Reset } else { Arrived::End };
        prop_assert_eq!(streams.close(1), Some(Parting { lingers: !unread, finished: false, told: (2, told) }));
        let again = streams.close(2);
        prop_assert_eq!(again.map(|parting| parting.lingers), Some(false));
    }
}

proptest! {
    #[test]
    fn a_connection_is_listed_until_both_ends_finish(length in 0usize..100) {
        let mut streams = joined();
        prop_assert_eq!(streams.send(1, &vec![0; length]), Ok(length));
        prop_assert_eq!(streams.listed(2), Some((Phase::Established, length)));
        prop_assert_eq!(streams.shutdown(1, Shut { read: false, write: true }), Ok(()));
        prop_assert_eq!(streams.listed(1), Some((Phase::FinWait2, 0)));
        prop_assert_eq!(streams.listed(2), Some((Phase::CloseWait, length.wrapping_add(1))));
        prop_assert_eq!(streams.shutdown(2, Shut { read: false, write: true }), Ok(()));
        prop_assert_eq!((streams.listed(1), streams.listed(2)), (None, None));
        prop_assert_eq!((streams.waited_out(1), streams.waited_out(2)), (true, false));
    }
}
