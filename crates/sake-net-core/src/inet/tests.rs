use proptest::prelude::*;

use super::*;

fn address() -> impl Strategy<Value = [u8; 4]> {
    prop_oneof![Just(ANY), Just([127, 0, 0, 1]), Just([127, 0, 0, 2])]
}

fn claim() -> impl Strategy<Value = Claim> {
    let transport = prop_oneof![Just(Transport::Stream), Just(Transport::Datagram)];
    let port = prop_oneof![Just(0u16), 2000u16..2004];
    (transport, address(), port, any::<bool>()).prop_map(|(transport, address, port, reuse)| Claim { transport, wanted: Endpoint { address, port }, reuse })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn no_two_sockets_share_an_address(claims in prop::collection::vec(claim(), 0..16)) {
        let mut ports = Ports::new();
        let mut held: Vec<(u64, Claim)> = Vec::new();
        for (id, claim) in (0u64..).zip(claims) {
            let got = ports.bind(id, claim, Right::Ordinary);
            let port = ports.endpoint(id).port;
            let clash = held.iter().any(|(_, other)| other.transport == claim.transport && Stack::Linux.clashes(other.wanted, claim.wanted) && !(claim.reuse && other.reuse));
            if claim.wanted.port == 0 {
                prop_assert_eq!(got, Ok(()));
                prop_assert!((FIRST_CHOSEN..=LAST_CHOSEN).contains(&port));
                prop_assert!(held.iter().all(|(_, other)| other.transport != claim.transport || other.wanted.port != port));
            } else {
                prop_assert_eq!(got, if clash { Err(Taken::InUse) } else { Ok(()) });
            }
            if got.is_ok() {
                held.push((id, Claim { wanted: Endpoint { port, ..claim.wanted }, ..claim }));
                prop_assert_eq!(ports.bind(id, claim, Right::Ordinary), Err(Taken::Bound));
            }
        }
        for (id, _) in held {
            ports.release(id);
            prop_assert_eq!(ports.endpoint(id), Endpoint::default());
        }
    }

    #[test]
    fn only_addresses_of_this_machine_are_taken(address: [u8; 4], port in 1u16..) {
        let mut ports = Ports::new();
        let claim = Claim { transport: Transport::Stream, wanted: Endpoint { address, port }, reuse: false };
        let here = matches!(address, [127 | 224..=239, ..] | [0, 0, 0, 0] | [255, 255, 255, 255]);
        prop_assert_eq!(local(address), here);
        let wanted = match (here, port < FIRST_UNPRIVILEGED) {
            (false, _) => Err(Taken::NotHere),
            (true, true) => Err(Taken::Denied),
            (true, false) => Ok(()),
        };
        prop_assert_eq!(ports.bind(1, claim, Right::Ordinary), wanted);
        let again = ports.bind(2, claim, Right::Privileged);
        prop_assert_eq!(again == Err(Taken::NotHere), !here);
    }

    #[test]
    fn a_connection_finds_its_listener(port in FIRST_UNPRIVILEGED.., to in address()) {
        let mut ports = Ports::new();
        let here = |address| Claim { transport: Transport::Stream, wanted: Endpoint { address, port }, reuse: true };
        let target = Endpoint { address: if to == ANY { [127, 0, 0, 1] } else { to }, port };
        prop_assert_eq!(ports.bind(1, here(ANY), Right::Ordinary), Ok(()));
        prop_assert_eq!(ports.bind(2, here([127, 0, 0, 2]), Right::Ordinary), Ok(()));
        prop_assert_eq!(ports.listener(Transport::Stream, target), None);
        prop_assert!(ports.listening(1).is_ok());
        prop_assert_eq!(ports.listener(Transport::Stream, target), Some(1));
        prop_assert_eq!(ports.listening(2), Err(Taken::InUse));
        prop_assert_eq!(ports.listener(Transport::Stream, target), Some(1));
        prop_assert_eq!(ports.listener(Transport::Datagram, target), None);
        prop_assert_eq!(ports.bind(3, here(ANY), Right::Ordinary), Err(Taken::InUse));
    }
}

#[test]
fn ports_run_out() {
    let mut ports = Ports::new();
    let claim = Claim { transport: Transport::Datagram, wanted: Endpoint::default(), reuse: false };
    let count = u64::from(LAST_CHOSEN - FIRST_CHOSEN) + 1;
    for id in 0..count {
        assert_eq!(ports.bind(id, claim, Right::Ordinary), Ok(()));
    }
    assert_eq!(ports.bind(count, claim, Right::Ordinary), Err(Taken::InUse));
    ports.release(7);
    assert_eq!(ports.bind(count, claim, Right::Ordinary), Ok(()));
}

proptest! {
    #[test]
    fn only_one_of_the_shared_ports_listens(port in 1024u16..2000) {
        let mut ports = Ports::new();
        let claim = Claim { transport: Transport::Stream, wanted: Endpoint { address: ANY, port }, reuse: false };
        prop_assert_eq!(ports.bind(1, claim, Right::Ordinary), Ok(()));
        prop_assert_eq!(ports.bind(2, claim, Right::Ordinary), Err(Taken::InUse));
        ports.share(1, true);
        prop_assert_eq!(ports.bind(2, Claim { reuse: true, ..claim }, Right::Ordinary), Ok(()));
        prop_assert_eq!(ports.listening(1), Ok(()));
        prop_assert_eq!(ports.listening(2), Err(Taken::InUse));
    }

    #[test]
    fn a_closed_connection_keeps_its_port_for_a_while(port in 1024u16..2000, start in 0u64..1000, reuse: bool) {
        let mut ports = Ports::new();
        ports.advance(start);
        let claim = Claim { transport: Transport::Stream, wanted: Endpoint { address: ANY, port }, reuse };
        ports.adopt(1, claim);
        let remote = Endpoint { address: [127, 0, 0, 1], port: 9 };
        ports.linger(1, claim.wanted, remote, false);
        prop_assert_eq!(ports.lingering(), vec![Lingering { local: claim.wanted, remote, both: false, seconds: LINGERING }]);
        let free = if reuse { Ok(()) } else { Err(Taken::InUse) };
        prop_assert_eq!(ports.bind(2, claim, Right::Ordinary), free);
        ports.release(2);
        ports.advance(start.saturating_add(LINGERING - 1));
        ports.linger_again(1);
        prop_assert_eq!(ports.lingering().first().map(|one| (one.both, one.seconds)), Some((true, LINGERING)));
        ports.advance(start.saturating_add(LINGERING));
        prop_assert_eq!(ports.bind(2, claim, Right::Ordinary), free);
        ports.release(2);
        ports.forget_remnant(1);
        prop_assert_eq!(ports.bind(2, claim, Right::Ordinary), Ok(()));
    }
}

proptest! {
    #[test]
    fn datagram_holders_come_in_the_order_they_took_the_port(first in 1u64..100, port in 1024u16..2000) {
        let mut ports = Ports::new();
        let claim = Claim { transport: Transport::Datagram, wanted: Endpoint { address: ANY, port }, reuse: true };
        let second = first.wrapping_sub(1);
        prop_assert_eq!(ports.bind(first, claim, Right::Ordinary), Ok(()));
        prop_assert_eq!(ports.bind(second, claim, Right::Ordinary), Ok(()));
        prop_assert_eq!(ports.datagram_holders(port), vec![(first, ANY), (second, ANY)]);
        prop_assert_eq!(ports.datagram_holders(port.wrapping_add(1)), vec![]);
    }
}
