use proptest::prelude::*;

use super::*;

fn address() -> impl Strategy<Value = [u8; 4]> {
    prop_oneof![Just(ANY), Just([127, 0, 0, 1]), Just([127, 0, 0, 2])]
}

fn claim() -> impl Strategy<Value = Claim> {
    let transport = prop_oneof![Just(Transport::Stream), Just(Transport::Datagram)];
    let port = prop_oneof![Just(0u16), 2000u16..2004];
    let group = prop_oneof![Just(Group::Alone), Just(Group::Joined { owner: 0 }), Just(Group::Joined { owner: 1 })];
    (transport, address(), port, any::<bool>(), group).prop_map(|(transport, address, port, reuse, group)| Claim { transport, wanted: Endpoint { address, port }, reuse, group })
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
            let clash = held.iter().any(|(_, other)| other.transport == claim.transport && Stack::Linux.clashes(other.wanted, claim.wanted) && !(claim.reuse && other.reuse) && !matches!((claim.group, other.group), (Group::Joined { owner: a }, Group::Joined { owner: b }) if a == b));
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
        let claim = Claim { transport: Transport::Stream, wanted: Endpoint { address, port }, reuse: false, group: Group::Alone };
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
        let here = |address| Claim { transport: Transport::Stream, wanted: Endpoint { address, port }, reuse: true, group: Group::Alone };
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
    let claim = Claim { transport: Transport::Datagram, wanted: Endpoint::default(), reuse: false, group: Group::Alone };
    let count = u64::from(LAST_CHOSEN - FIRST_CHOSEN) + 1;
    for (id, port) in (1..count).zip(FIRST_CHOSEN..) {
        ports.adopt(id, Claim { wanted: Endpoint { port, ..claim.wanted }, ..claim });
    }
    assert_eq!(ports.bind(0, claim, Right::Ordinary), Ok(()));
    assert_eq!(ports.bind(count, claim, Right::Ordinary), Err(Taken::InUse));
    ports.release(7);
    assert_eq!(ports.bind(count, claim, Right::Ordinary), Ok(()));
}

proptest! {
    #[test]
    fn only_one_of_the_shared_ports_listens(port in 1024u16..2000) {
        let mut ports = Ports::new();
        let claim = Claim { transport: Transport::Stream, wanted: Endpoint { address: ANY, port }, reuse: false, group: Group::Alone };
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
        let claim = Claim { transport: Transport::Stream, wanted: Endpoint { address: ANY, port }, reuse, group: Group::Alone };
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
        let claim = Claim { transport: Transport::Datagram, wanted: Endpoint { address: ANY, port }, reuse: true, group: Group::Alone };
        let second = first.wrapping_sub(1);
        prop_assert_eq!(ports.bind(first, claim, Right::Ordinary), Ok(()));
        prop_assert_eq!(ports.bind(second, claim, Right::Ordinary), Ok(()));
        prop_assert_eq!(ports.datagram_holders(port), vec![(first, ANY), (second, ANY)]);
        prop_assert_eq!(ports.datagram_holders(port.wrapping_add(1)), vec![]);
    }
}

/// 表への一つの操作。
#[derive(Clone, Copy, Debug)]
enum Step {
    Bind(u64, Claim),
    Listen(u64),
    Share(u64, bool),
    Linger(u64, bool),
    LingerAgain(u64),
    Forget(u64),
    Release(u64),
    Advance(u64),
}

fn step() -> impl Strategy<Value = Step> {
    let id = 0u64..6;
    prop_oneof![
        (id.clone(), claim()).prop_map(|(id, claim)| Step::Bind(id, claim)),
        id.clone().prop_map(Step::Listen),
        (id.clone(), any::<bool>()).prop_map(|(id, reuse)| Step::Share(id, reuse)),
        (id.clone(), any::<bool>()).prop_map(|(id, both)| Step::Linger(id, both)),
        id.clone().prop_map(Step::LingerAgain),
        id.clone().prop_map(Step::Forget),
        id.prop_map(Step::Release),
        (0u64..90).prop_map(Step::Advance),
    ]
}

/// 操作を表へ施して、答えを文にする。時刻は進むだけ。
fn apply(ports: &mut Ports, now: &mut u64, step: Step) -> String {
    match step {
        Step::Bind(id, claim) => format!("{:?} {:?}", ports.bind(id, claim, Right::Ordinary), ports.endpoint(id)),
        Step::Listen(id) => format!("{:?}", ports.listening(id)),
        Step::Share(id, reuse) => {
            ports.share(id, reuse);
            String::new()
        }
        Step::Linger(id, both) => {
            let local = ports.endpoint(id);
            ports.linger(id, local, Endpoint { address: [127, 0, 0, 1], port: 5000 }, both);
            String::new()
        }
        Step::LingerAgain(id) => {
            ports.linger_again(id);
            String::new()
        }
        Step::Forget(id) => {
            ports.forget_remnant(id);
            String::new()
        }
        Step::Release(id) => {
            ports.release(id);
            String::new()
        }
        Step::Advance(seconds) => {
            *now = now.saturating_add(seconds);
            ports.advance(*now);
            String::new()
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どんな順の操作でも、待ち受けは重ならず、残りは期限を越えない。途中で保存して読み戻しても、続きは同じ。
    #[test]
    fn any_history_keeps_the_table_sound(steps in prop::collection::vec(step(), 0..40), saved_at in 0usize..40, windows: bool) {
        let stack = if windows { Stack::Windows } else { Stack::Linux };
        let (mut ports, mut now) = (Ports::of(stack), 0);
        let mut restored: Option<(Ports, u64)> = None;
        for (index, step) in steps.into_iter().enumerate() {
            if index == saved_at {
                let loaded = sake_save::read::<Ports>(&sake_save::write(&ports));
                prop_assert!(loaded.as_ref().is_ok_and(|loaded| *loaded == ports));
                restored = loaded.ok().map(|loaded| (loaded, now));
            }
            let answer = apply(&mut ports, &mut now, step);
            if let Some((other, other_now)) = &mut restored {
                prop_assert_eq!(apply(other, other_now, step), answer);
                prop_assert!(*other == ports);
            }
            let listening: Vec<Claim> = ports.held.values().filter(|held| held.listening).map(|held| held.claim).collect();
            for (at, first) in listening.iter().enumerate() {
                for second in listening.iter().skip(at.saturating_add(1)) {
                    prop_assert!(first.transport != second.transport || !stack.clashes(first.wanted, second.wanted));
                }
            }
            prop_assert!(ports.lingering().iter().all(|one| (1..=LINGERING).contains(&one.seconds)));
        }
        ports.advance(now.saturating_add(LINGERING));
        prop_assert!(ports.lingering().is_empty());
    }
}
