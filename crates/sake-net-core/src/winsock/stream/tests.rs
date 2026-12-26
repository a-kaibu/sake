//! 接続の状態の試験。

use proptest::prelude::*;

use super::{BUFFERED, Connected, Dial, Filling, How, LARGEST, REFUSAL, Failure, outside};
use crate::inet::{Endpoint, Transport};
use crate::winsock::{Denied, Machine};

const HERE: [u8; 4] = [127, 0, 0, 1];

fn here(port: u16) -> Endpoint {
    Endpoint { address: HERE, port }
}

/// port 7000 で待ち受けるソケット 0 のある機械。
fn listening(backlog: i32) -> Machine<u8> {
    let mut machine = Machine::default();
    machine.bind(0, Transport::Stream, here(7000)).expect("bind");
    machine.listen(0, Transport::Stream, backlog).expect("listen");
    machine
}

fn dial(now: u64) -> Dial {
    Dial { to: here(7000), now }
}

/// 1 がつなぎ、2 が受け付けた機械。
fn joined() -> Machine<u8> {
    let mut machine = listening(1);
    assert_eq!(machine.connect(1, dial(0)), Ok(Connected::Joined));
    let accepted = machine.accept(0, Transport::Stream).expect("accept");
    assert_eq!(Some(accepted.remote), machine.name(1));
    machine.adopt(2, accepted);
    machine
}

#[test]
fn a_connection_is_accepted_and_carries_bytes() {
    let mut machine = joined();
    assert_eq!(machine.name(2), Some(here(7000)));
    assert_eq!(machine.remote(1), Some(here(7000)));
    assert_eq!(machine.connect(1, dial(0)), Err(Denied::AlreadyConnected));
    assert_eq!(machine.connect(0, dial(0)), Err(Denied::Invalid));
    let mut out = [0; 8];
    assert_eq!(machine.receive(2, &mut out, false), Err(Denied::WouldBlock));
    assert_eq!(machine.send(1, b"hello"), Ok(5));
    assert_eq!(machine.available(2), 5);
    assert_eq!(machine.receive(2, &mut out, true), Ok(5));
    assert_eq!(machine.receive(2, &mut out[..2], false), Ok(2));
    assert_eq!(machine.available(2), 3);
    assert_eq!(machine.shutdown(1, How::Send), Ok(()));
    assert_eq!(machine.shutdown(1, How::Send), Ok(()));
    assert_eq!(machine.send(1, b"x"), Err(Denied::Shutdown));
    assert_eq!(machine.receive(2, &mut out, false), Ok(3));
    assert_eq!(machine.receive(2, &mut out, false), Ok(0));
    assert_eq!(machine.receive(2, &mut out, false), Ok(0));
    assert_eq!(machine.send(2, b"back"), Ok(4));
    assert_eq!(machine.receive(1, &mut out, false), Ok(4));
    assert_eq!(machine.shutdown(1, How::Receive), Ok(()));
    assert_eq!(machine.receive(1, &mut out, false), Err(Denied::Shutdown));
}

#[test]
fn a_closed_peer_ends_then_aborts() {
    let mut machine = joined();
    machine.close(2);
    let mut out = [0; 8];
    assert_eq!(machine.receive(1, &mut out, false), Ok(0));
    assert_eq!(machine.send(1, b"a"), Ok(1));
    assert_eq!(machine.send(1, b"b"), Err(Denied::Aborted));
    assert_eq!(machine.receive(1, &mut out, false), Err(Denied::Aborted));
    assert_eq!(machine.shutdown(1, How::Both), Ok(()));
}

#[test]
fn unread_bytes_at_close_reset_the_peer_for_good() {
    let mut machine = joined();
    assert_eq!(machine.send(1, b"unread"), Ok(6));
    machine.close(2);
    let mut out = [0; 8];
    for _ in 0..2 {
        assert_eq!(machine.receive(1, &mut out, false), Err(Denied::Reset));
        assert_eq!(machine.send(1, b"a"), Err(Denied::Reset));
    }
}

#[test]
fn a_closed_listener_resets_what_waits() {
    let mut machine = listening(1);
    assert_eq!(machine.connect(1, dial(0)), Ok(Connected::Joined));
    assert_eq!(machine.send(1, b"a"), Ok(1));
    machine.close(0);
    assert_eq!(machine.receive(1, &mut [0; 1], false), Err(Denied::Reset));
    // 待ち受けと受け付け待ちの端の port は空く。
    assert_eq!(machine.bind(3, Transport::Stream, here(7000)), Ok(()));
}

#[test]
fn a_refused_dial_is_remembered_until_the_next_one() {
    let mut machine: Machine<u8> = Machine::default();
    assert_eq!(machine.connect(1, dial(10)), Ok(Connected::FailedAt { at: 10 + REFUSAL, failure: Failure::Refused }));
    machine.fail_later(1, 10 + REFUSAL, Failure::Refused);
    assert_eq!(machine.connect(1, dial(11)), Err(Denied::AlreadyConnecting));
    assert_eq!(machine.send(1, b"a"), Err(Denied::NotConnected));
    assert!(machine.failure_by_now(1, 11).is_none());
    assert_eq!(machine.failure_by_now(1, 10 + REFUSAL), Some(Failure::Refused));
    assert_eq!(machine.failure_by_now(1, 10 + REFUSAL), Some(Failure::Refused));
    assert_eq!(machine.connect(1, dial(10 + REFUSAL)), Ok(Connected::FailedAt { at: 10 + 2 * REFUSAL, failure: Failure::Refused }));
}

#[test]
fn a_full_buffer_holds_the_sender_back() {
    let mut machine = joined();
    let chunk = vec![1; BUFFERED];
    assert_eq!(machine.send(1, &chunk), Ok(BUFFERED));
    assert_eq!(machine.send(1, b"a"), Err(Denied::WouldBlock));
    assert_eq!(machine.send(1, b""), Ok(0));
    assert_eq!(machine.receive(2, &mut [0; 1], false), Ok(1));
    assert_eq!(machine.send(1, b"a"), Ok(1));
}

proptest! {
    /// 待ち受けの列には max(1, backlog) までが入り、受け付けはつないだ順。
    #[test]
    fn the_queue_takes_up_to_the_backlog_in_order(backlog in -2..6i32, dials in 0..10u8) {
        let mut machine = listening(backlog);
        let room = backlog.max(1).unsigned_abs();
        let mut queued = Vec::new();
        for owner in 1..=dials {
            let answer = machine.connect(owner, dial(0)).expect("connect");
            prop_assert_eq!(answer == Connected::Joined, u32::from(owner) <= room);
            if answer == Connected::Joined {
                queued.push(machine.name(owner));
            }
        }
        for name in queued {
            let accepted = machine.accept(0, Transport::Stream).expect("accept");
            prop_assert_eq!(Some(accepted.remote), name);
        }
        prop_assert_eq!(machine.accept(0, Transport::Stream), Err(Denied::WouldBlock));
    }

    /// どの順に送り受けしても、受けた内容は送った内容の初めから続く。
    #[test]
    fn bytes_arrive_in_the_order_sent(steps in proptest::collection::vec((any::<bool>(), 0..40usize), 0..30)) {
        let mut machine = joined();
        let (mut sent, mut got) = (Vec::new(), Vec::new());
        let mut next = 0u8;
        for (send, len) in steps {
            if send {
                let data: Vec<u8> = (0..len).map(|_| { next = next.wrapping_add(1); next }).collect();
                prop_assert_eq!(machine.send(1, &data), Ok(len));
                sent.extend(data);
            } else {
                let mut out = vec![0; len];
                if let Ok(count) = machine.receive(2, &mut out, false) {
                    got.extend_from_slice(&out[..count]);
                }
            }
        }
        prop_assert_eq!(&sent[..got.len()], &got[..]);
        prop_assert_eq!(machine.available(2), sent.len().saturating_sub(got.len()));
    }

    /// 揃えるまで待つ入れ物は、届いた長さを足していき、長さに届くと待たない。書く番地は書いた長さだけ進む。
    #[test]
    fn a_filling_advances_until_full(len in any::<u32>(), counts in proptest::collection::vec(any::<u32>(), 0..8), base in any::<u32>(), all in any::<bool>()) {
        let mut filling = Filling::new(len, all);
        for count in counts {
            let count = count.min(filling.room());
            let before = filling;
            filling = filling.took(count);
            prop_assert_eq!(filling.got(), before.got().saturating_add(count));
            prop_assert_eq!(filling.at(base), base.wrapping_add(filling.got()));
            prop_assert!(filling.room() <= LARGEST && filling.room() <= len.saturating_sub(filling.got()));
            prop_assert_eq!(filling.wants_more(count), all && count != 0 && filling.got() < len);
        }
    }

    /// 待ち受けの列と切れ方の問いは、つなぐ・送る・閉じるの後の状態と合う。
    #[test]
    fn the_questions_follow_the_connection(sent in 0..8usize, refused_at in any::<u32>(), now in any::<u32>()) {
        let mut machine = listening(1);
        prop_assert_eq!(machine.pending(0, Transport::Stream), Ok(false));
        prop_assert_eq!(machine.connect(1, dial(0)), Ok(Connected::Joined));
        prop_assert_eq!(machine.pending(0, Transport::Stream), Ok(true));
        let accepted = machine.accept(0, Transport::Stream).expect("accept");
        machine.adopt(2, accepted);
        prop_assert_eq!(machine.send(1, &vec![0; sent]), Ok(sent));
        prop_assert!(!machine.failed(1));
        prop_assert!(!machine.streams.over(accepted.end));
        machine.close(2);
        // 読み残しがあれば切断され、無ければ終わりを読める。
        prop_assert_eq!(machine.failed(1), sent != 0);
        prop_assert_eq!(machine.streams.broken(*machine.numbers.get(&1).expect("number")), sent != 0);
        let number = *machine.numbers.get(&1).expect("number");
        prop_assert!(machine.streams.over(number));
        machine.fail_later(3, u64::from(refused_at), Failure::NoAddress);
        prop_assert_eq!(machine.failure_by_now(3, u64::from(now)), (now >= refused_at).then_some(Failure::NoAddress));
    }
}

proptest! {
    /// 127.0.0.0/8 の外への接続はすぐ失敗し、どの待ち受けにもつながらない。
    #[test]
    fn outside_addresses_never_join(first in any::<u8>(), rest in any::<[u8; 3]>(), port in 1..u16::MAX, now in any::<u32>()) {
        prop_assume!(first != 127);
        let [second, third, fourth] = rest;
        let address = [first, second, third, fourth];
        prop_assume!(address != [0; 4]);
        let failure = if (224..=239).contains(&first) || address == [255; 4] { Failure::NoAddress } else { Failure::Unreachable };
        prop_assert_eq!(outside(address), Some(failure));
        let mut machine: Machine<u8> = Machine::default();
        let dial = Dial { to: Endpoint { address, port }, now: u64::from(now) };
        prop_assert_eq!(machine.connect(1, dial), Ok(Connected::FailedAt { at: u64::from(now), failure }));
        prop_assert_eq!(machine.name(1).map(|name| name.address), Some([0; 4]));
    }
}
