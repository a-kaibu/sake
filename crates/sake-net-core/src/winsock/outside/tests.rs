//! 外との通信の決定的な模擬試験: ゲストの呼び出しと呼ぶ側の働き (返事・失敗・中継・切断) を任意の順に混ぜ、
//! 内容が欠けず、順を保ち、失敗がゲストに伝わることを確かめる。

use proptest::prelude::*;

use crate::inet::attempts::Unreached;
use crate::inet::outbound::{Checks, Distrust, Outbound, Secure, SecureOutbound as _, Stalled};
use crate::winsock::outside::Resolver as _;
use crate::winsock::resolve::Found;
use crate::inet::Endpoint;
use crate::winsock::datagram::Front;
use crate::winsock::stream::{Connected, Dial, Failure, How};
use crate::winsock::{Denied, Machine};

const SOURCE: [u8; 4] = [192, 168, 0, 2];
const SERVER: Endpoint = Endpoint { address: [203, 0, 113, 7], port: 80 };
const LOCAL: Endpoint = Endpoint { address: SOURCE, port: 40_000 };

fn networked() -> Machine<u8> {
    let mut machine = Machine::default();
    machine.open_network(SOURCE);
    machine
}

/// `owner` を外の [`SERVER`] へつなぎ、呼ぶ側が受け取った端を返す。
fn joined(machine: &mut Machine<u8>, owner: u8) -> u64 {
    assert_eq!(machine.connect(owner, Dial { to: SERVER, now: 5 }), Ok(Connected::Dialing));
    let [(dialer, to)] = machine.dials().try_into().unwrap();
    assert_eq!(to, SERVER);
    machine.dialled(dialer, LOCAL).unwrap().unwrap()
}

/// 接続の上の一手。
#[derive(Clone, Debug)]
enum Step {
    GuestSends(Vec<u8>),
    GuestReceives(usize),
    HostSends(Vec<u8>),
    HostReceives(usize),
}

fn step() -> impl Strategy<Value = Step> {
    let data = || prop::collection::vec(any::<u8>(), 1..2000);
    prop_oneof![data().prop_map(Step::GuestSends), (1usize..3000).prop_map(Step::GuestReceives), data().prop_map(Step::HostSends), (1usize..3000).prop_map(Step::HostReceives)]
}

proptest! {
    #[test]
    fn bytes_cross_in_order_however_the_steps_interleave(steps in prop::collection::vec(step(), 0..60)) {
        let mut machine = networked();
        let end = joined(&mut machine, 1);
        let (mut up_sent, mut up_got, mut down_sent, mut down_got) = (Vec::<u8>::new(), Vec::<u8>::new(), Vec::<u8>::new(), Vec::<u8>::new());
        let mut piece = [0u8; 3000];
        for step in steps {
            match step {
                Step::GuestSends(data) => {
                    let count = machine.send(1, &data).unwrap();
                    up_sent.extend(data.iter().take(count));
                }
                Step::HostSends(data) => {
                    let count = match Outbound::send(&mut machine, &end, &data) {
                        Ok(count) => count,
                        Err(stalled) => {
                            prop_assert_eq!(stalled, Stalled::Later);
                            0
                        }
                    };
                    down_sent.extend(data.iter().take(count));
                }
                Step::GuestReceives(room) => match machine.receive(1, piece.get_mut(..room).unwrap(), false) {
                    Ok(count) => down_got.extend(piece.iter().take(count)),
                    Err(denied) => prop_assert_eq!(denied, Denied::WouldBlock),
                },
                Step::HostReceives(room) => match Outbound::receive(&mut machine, &end, piece.get_mut(..room).unwrap()) {
                    Ok(count) => up_got.extend(piece.iter().take(count)),
                    Err(stalled) => prop_assert_eq!(stalled, Stalled::Later),
                },
            }
        }
        prop_assert!(up_sent.starts_with(&up_got));
        prop_assert!(down_sent.starts_with(&down_got));
        // 終わりを伝えると、双方は残りを読み切って 0 を読む。
        prop_assert_eq!(machine.shutdown(1, How::Send), Ok(()));
        prop_assert_eq!(machine.finish(&end), Ok(()));
        loop {
            let count = Outbound::receive(&mut machine, &end, &mut piece).unwrap();
            if count == 0 { break }
            up_got.extend(piece.iter().take(count));
        }
        loop {
            let count = machine.receive(1, &mut piece, false).unwrap();
            if count == 0 { break }
            down_got.extend(piece.iter().take(count));
        }
        prop_assert_eq!(up_got, up_sent);
        prop_assert_eq!(down_got, down_sent);
        machine.close(1);
        Outbound::close(&mut machine, end);
        prop_assert!(!machine.networking());
    }

    #[test]
    fn a_dial_that_fails_is_told(why in prop_oneof![Just(Unreached::Refused), Just(Unreached::Network), Just(Unreached::Host), Just(Unreached::TimedOut)], later in any::<u64>()) {
        let mut machine = networked();
        prop_assert_eq!(machine.connect(1, Dial { to: SERVER, now: 0 }), Ok(Connected::Dialing));
        prop_assert!(machine.dialing(1) && machine.networking());
        prop_assert_eq!(machine.connect(1, Dial { to: SERVER, now: later }), Err(Denied::AlreadyConnecting));
        let [(dialer, _)] = machine.dials().try_into().unwrap();
        prop_assert!(machine.dials().is_empty());
        machine.unreached(dialer, why);
        prop_assert!(!machine.dialing(1) && !machine.networking());
        let told = match why {
            Unreached::Refused => Failure::Refused,
            Unreached::Network | Unreached::Host => Failure::Unreachable,
            Unreached::TimedOut => Failure::TimedOut,
        };
        prop_assert_eq!(machine.failure_by_now(1, later), Some(told));
    }

    #[test]
    fn a_closed_socket_leaves_nothing_to_answer(closed_first in any::<bool>()) {
        let mut machine = networked();
        prop_assert_eq!(machine.connect(1, Dial { to: SERVER, now: 0 }), Ok(Connected::Dialing));
        let [(dialer, _)] = machine.dials().try_into().unwrap();
        if closed_first {
            machine.close(1);
            prop_assert_eq!(machine.dialled(dialer, LOCAL), Ok(None));
        } else {
            let end = machine.dialled(dialer, LOCAL).unwrap().unwrap();
            machine.close(1);
            prop_assert_eq!(Outbound::receive(&mut machine, &end, &mut [0; 4]), Ok(0));
            machine.reset(end);
        }
        prop_assert!(!machine.networking());
    }

    #[test]
    fn datagrams_go_out_and_answers_come_back(data in prop::collection::vec(any::<u8>(), 0..100), connected in any::<bool>()) {
        let mut machine = networked();
        if connected {
            prop_assert_eq!(machine.datagram_connect(1, SERVER), Ok(()));
        }
        let to = (!connected).then_some(SERVER);
        prop_assert_eq!(machine.datagram_send(1, to, &data), Ok(data.len()));
        let [letter] = machine.letters().try_into().unwrap();
        prop_assert_eq!((letter.to, letter.connected, &letter.data), (SERVER, connected, &data));
        prop_assert!(machine.listening(letter.sender) && machine.networking());
        // 相手を決めたソケットは、相手でない所からの返事を受けない。
        machine.deliver(letter.sender, Endpoint { port: 81, ..SERVER }, b"other");
        machine.deliver(letter.sender, SERVER, &data);
        if !connected {
            prop_assert_eq!(machine.datagram_front(1), Ok(Front::Data { from: Endpoint { port: 81, ..SERVER }, bytes: b"other" }));
            machine.datagram_consume(1);
        }
        prop_assert_eq!(machine.datagram_front(1), Ok(Front::Data { from: SERVER, bytes: &data }));
        machine.datagram_consume(1);
        // 届かない知らせは、相手を決めたソケットだけが受ける。
        machine.bounce(letter.sender, Unreached::Refused);
        let told = if connected { Ok(Front::Failed { to: SERVER }) } else { Err(Denied::WouldBlock) };
        prop_assert_eq!(machine.datagram_front(1), told);
        let address = if connected { Some(SOURCE) } else { Some([0; 4]) };
        prop_assert_eq!(machine.name(1).map(|name| name.address), address);
        machine.close(1);
        prop_assert!(!machine.listening(letter.sender) && !machine.networking());
    }
}

/// 引き受けていなければ、外はすぐ失敗する。
#[test]
fn without_a_host_nothing_leaves() {
    let mut machine = Machine::<u8>::default();
    assert_eq!(machine.connect(1, Dial { to: SERVER, now: 0 }), Ok(Connected::FailedAt { at: 0, failure: Failure::Unreachable }));
    assert_eq!(machine.datagram_send(2, Some(SERVER), &[1]), Err(Denied::NetworkUnreachable));
    assert!(machine.dials().is_empty() && machine.letters().is_empty() && !machine.networking());
    assert_eq!(machine.name(1).map(|name| name.address), Some([0; 4]));
}

/// 名前の問いは一度だけ呼ぶ側に渡り、答えを受け取るまで外を待ち、止めた問いの答えは捨てる。
#[test]
fn a_lookup_waits_for_its_answer() {
    let mut machine: Machine<u32> = Machine::default();
    machine.open_network([10, 0, 0, 2]);
    let kept = machine.look_up(b"a.test".to_vec());
    let dropped = machine.look_up(b"b.test".to_vec());
    assert!(machine.networking());
    assert_eq!(machine.lookups(), [(kept, b"a.test".to_vec()), (dropped, b"b.test".to_vec())]);
    assert!(machine.lookups().is_empty());
    assert_eq!(machine.answer_of(kept), None);
    machine.forget_lookup(dropped);
    machine.resolved(dropped, Found { four: vec![[1, 2, 3, 4]], ..Found::default() });
    let found = Found { four: vec![[5, 6, 7, 8]], six: true, canonical: Some(b"c.test".to_vec()) };
    machine.resolved(kept, found.clone());
    assert_eq!(machine.answer_of(dropped), None);
    assert_eq!(machine.answer_of(kept), Some(found));
    assert_eq!(machine.answer_of(kept), None);
    assert!(!machine.networking());
}

proptest! {
    #[test]
    fn a_secure_dial_is_asked_for_with_its_name(name in "[a-z]{1,12}\\.test", why in prop::sample::select(vec![Distrust::Issuer, Distrust::Date, Distrust::Name, Distrust::Handshake]), date: bool) {
        let server_of = |name: String| Secure { name, ignored: Checks { date, ..Checks::default() } };
        let mut machine = networked();
        prop_assert_eq!(machine.connect_secure(1, Dial { to: SERVER, now: 0 }, server_of(name.clone())), Ok(Connected::Dialing));
        prop_assert!(machine.dials().is_empty());
        let asked = machine.secure_dials();
        prop_assert!(machine.secure_dials().is_empty());
        let [(dialer, to, server)] = <[(u64, Endpoint, Secure); 1]>::try_from(asked).unwrap();
        prop_assert_eq!(to, SERVER);
        prop_assert_eq!(server, server_of(name.clone()));
        prop_assert_eq!(machine.distrust_of(1), None);
        machine.distrusted(dialer, why);
        prop_assert_eq!(machine.distrust_of(1), Some(why));
        prop_assert!(!machine.dialing(1));
        prop_assert_eq!(machine.failure_by_now(1, 0), Some(Failure::Refused));
        prop_assert_eq!(machine.connect_secure(1, Dial { to: SERVER, now: 1 }, server_of(name)), Ok(Connected::Dialing));
        prop_assert_eq!(machine.distrust_of(1), None);
    }

    #[test]
    fn a_secure_dial_stays_outside_the_machine(port in 1u16.., name in "[a-z]{1,12}") {
        let server = Secure { name, ignored: Checks::default() };
        let mut machine = networked();
        let loopback = Endpoint { address: [127, 0, 0, 1], port };
        prop_assert_eq!(machine.connect_secure(1, Dial { to: loopback, now: 0 }, server.clone()), Err(Denied::OperationNotSupported));
        let mut alone: Machine<u8> = Machine::default();
        prop_assert_eq!(alone.connect_secure(1, Dial { to: SERVER, now: 3 }, server), Ok(Connected::FailedAt { at: 3, failure: Failure::Unreachable }));
    }
}
