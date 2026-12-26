//! 接続の状態の試験。

use proptest::prelude::*;

use super::{BUFFERED, Connected, Dial, How, REFUSAL};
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
    assert_eq!(machine.connect(1, dial(10)), Ok(Connected::RefusedAt(10 + REFUSAL)));
    machine.refuse_later(1, 10 + REFUSAL);
    assert_eq!(machine.connect(1, dial(11)), Err(Denied::AlreadyConnecting));
    assert_eq!(machine.send(1, b"a"), Err(Denied::NotConnected));
    assert!(!machine.refused_by_now(1, 11));
    assert!(machine.refused_by_now(1, 10 + REFUSAL));
    assert!(machine.refused_by_now(1, 10 + REFUSAL));
    assert_eq!(machine.connect(1, dial(10 + REFUSAL)), Ok(Connected::RefusedAt(10 + 2 * REFUSAL)));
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
        prop_assert_eq!(machine.available(2), sent.len() - got.len());
    }
}
