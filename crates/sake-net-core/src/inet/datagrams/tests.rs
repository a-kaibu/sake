use proptest::prelude::*;

use super::*;
use crate::inet::attempts::Unreached;
use crate::local::Shut;

fn datagram(length: usize) -> Datagram {
    Datagram { from: Endpoint { address: [127, 0, 0, 1], port: 9 }, data: vec![0; length] }
}

fn drained(datagrams: &mut Datagrams) -> usize {
    let mut count = 0usize;
    while datagrams.front(1).is_some() {
        datagrams.consume(1);
        count = count.wrapping_add(1);
    }
    count
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn longer_datagrams_cost_more(length in 0usize..LARGEST) {
        prop_assert!(cost(length) >= length.saturating_add(635));
        prop_assert!(cost(length) <= cost(length.saturating_add(1)));
    }

    #[test]
    fn a_full_queue_drops(length in 0usize..3000) {
        let mut datagrams = Datagrams::new();
        datagrams.open(1);
        for _ in 0..=ROOM.div_euclid(cost(length)) {
            datagrams.deliver(1, datagram(length));
        }
        let fit = ROOM.div_euclid(cost(length));
        prop_assert_eq!(datagrams.usage(1), (fit.wrapping_mul(cost(length)), 1));
        prop_assert_eq!(drained(&mut datagrams), fit);
    }

    #[test]
    fn room_comes_back_in_quarters(taken in 1usize..40) {
        let mut datagrams = Datagrams::new();
        datagrams.open(1);
        let all = ROOM.div_euclid(cost(1000));
        for _ in 0..all {
            datagrams.deliver(1, datagram(1000));
        }
        for _ in 0..taken {
            datagrams.consume(1);
        }
        for _ in 0..all {
            datagrams.deliver(1, datagram(1000));
        }
        // (4 分の 1 がたまるたびに、まとめて戻る)
        let batch = ROOM.div_euclid(4).div_ceil(cost(1000));
        let back = taken.div_euclid(batch).wrapping_mul(batch);
        prop_assert_eq!(drained(&mut datagrams), all.wrapping_sub(taken).wrapping_add(back));
    }
}

proptest! {
    #[test]
    fn a_datagram_finds_the_closest_socket(port in 1u16.., connected: bool) {
        let from = Endpoint { address: [127, 0, 0, 1], port };
        let other = Endpoint { address: [127, 0, 0, 3], port };
        let mut datagrams = Datagrams::new();
        datagrams.open(1);
        datagrams.open(2);
        datagrams.open(3);
        let holders = [(1, ANY), (2, [127, 0, 0, 1]), (3, [127, 0, 0, 1])];
        prop_assert_eq!(datagrams.receiver(&holders, [127, 0, 0, 1], from), Some(3));
        prop_assert_eq!(datagrams.receiver(&holders, [127, 0, 0, 2], from), Some(1));
        datagrams.connect(2, Some(if connected { from } else { other }));
        prop_assert_eq!(datagrams.receiver(&holders, [127, 0, 0, 1], from), Some(if connected { 2 } else { 3 }));
    }
}

proptest! {
    #[test]
    fn what_a_socket_remembers(connected: bool, read: bool, write: bool) {
        let peer = Endpoint { address: [127, 0, 0, 1], port: 9 };
        let mut datagrams = Datagrams::new();
        datagrams.open(1);
        datagrams.connect(1, connected.then_some(peer));
        datagrams.refuse(1);
        prop_assert_eq!(datagrams.peer(1), connected.then_some(peer));
        prop_assert_eq!(datagrams.failed(1), connected);
        prop_assert_eq!(datagrams.fault(1), connected.then_some(Unreached::Refused));
        prop_assert_eq!(datagrams.fault(1), None);
        datagrams.shutdown(1, Shut { read, write });
        prop_assert_eq!(datagrams.shut(1), Shut { read, write });
        prop_assert!(!datagrams.chosen(1));
        datagrams.choose(1);
        prop_assert!(datagrams.chosen(1));
        datagrams.close(1);
        prop_assert_eq!((datagrams.peer(1), datagrams.chosen(1), datagrams.shut(1)), (None, false, Shut::default()));
    }
}

proptest! {
    #[test]
    fn outside_letters_and_answers(port in 1u16.., data in prop::collection::vec(any::<u8>(), 0..64), connected: bool) {
        let to = Endpoint { address: [192, 0, 2, 7], port };
        let stranger = Endpoint { address: [198, 51, 100, 2], port };
        let mut datagrams = Datagrams::new();
        datagrams.open(1);
        prop_assert!(!datagrams.awaiting());
        datagrams.connect(1, connected.then_some(to));
        let letter = Outgoing { id: 1, to, connected, data: data.clone() };
        datagrams.post(letter.clone());
        prop_assert!(datagrams.awaiting() && datagrams.open_still(1));
        prop_assert_eq!(datagrams.collect(), vec![letter]);
        prop_assert_eq!(datagrams.collect(), vec![]);
        datagrams.arrive(1, Datagram { from: stranger, data: data.clone() });
        prop_assert_eq!(datagrams.front(1).is_some(), !connected);
        datagrams.bounce(1, Unreached::Host);
        prop_assert_eq!(datagrams.fault(1), Some(Unreached::Host));
        datagrams.close(1);
        prop_assert!(!datagrams.awaiting() && !datagrams.open_still(1));
    }
}
