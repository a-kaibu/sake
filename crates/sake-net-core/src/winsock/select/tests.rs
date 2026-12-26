//! `select` の集合の扱いの試験。

use proptest::prelude::*;

use super::{Interest, SETS, deadline, distinct, gather};
use crate::inet::{Endpoint, Transport};
use crate::winsock::Machine;
use crate::winsock::stream::{Connected, Dial, REFUSAL};

#[test]
fn the_machine_tells_what_is_ready() {
    let here = Endpoint { address: [127, 0, 0, 1], port: 7000 };
    let mut machine: Machine<u8> = Machine::default();
    let ready = |machine: &Machine<u8>, owner| machine.readiness(owner, Transport::Stream, 0);
    let nothing = Interest::default();
    let writable = Interest { write: true, ..nothing };
    let both = Interest { read: true, write: true, except: false };
    machine.bind(0, Transport::Stream, here).expect("bind");
    machine.listen(0, Transport::Stream, 1).expect("listen");
    assert_eq!(ready(&machine, 0), nothing);
    assert_eq!(ready(&machine, 1), nothing);
    assert_eq!(machine.connect(1, Dial { to: here, now: 0 }), Ok(Connected::Joined));
    assert_eq!(ready(&machine, 0), Interest { read: true, ..nothing });
    assert_eq!(ready(&machine, 1), writable);
    let accepted = machine.accept(0, Transport::Stream).expect("accept");
    machine.adopt(2, accepted);
    assert_eq!(machine.send(1, b"a"), Ok(1));
    assert_eq!(ready(&machine, 2), both);
    machine.close(1);
    assert_eq!(ready(&machine, 2), both);
    assert_eq!(machine.readiness(9, Transport::Datagram, 0), writable);
    machine.refuse_later(3, REFUSAL);
    assert_eq!(machine.refusal_after(3, 0), Some(REFUSAL));
    assert_eq!(ready(&machine, 3), nothing);
    assert_eq!(machine.readiness(3, Transport::Stream, REFUSAL), Interest { except: true, ..nothing });
    assert_eq!(machine.refusal_after(3, REFUSAL), None);
}

proptest! {
    /// 数えたソケットは初めて現れた順に一つずつで、問いは現れた集合と合う。
    #[test]
    fn members_keep_their_first_order(read in proptest::collection::vec(0..6u32, 0..6), write in proptest::collection::vec(0..6u32, 0..6), except in proptest::collection::vec(0..6u32, 0..6)) {
        let members = gather([&read, &write, &except]);
        let all: Vec<u32> = read.iter().chain(&write).chain(&except).copied().collect();
        let mut order = all.clone();
        let mut seen = Vec::new();
        order.retain(|socket| {
            let new = !seen.contains(socket);
            seen.push(*socket);
            new
        });
        let listed: Vec<u32> = members.iter().map(|&(socket, _)| socket).collect();
        prop_assert_eq!(listed, order);
        for (socket, wanted) in members {
            for (set, sockets) in SETS.into_iter().zip([&read, &write, &except]) {
                prop_assert_eq!(wanted.of(set), sockets.contains(&socket));
            }
            let met = wanted.met(Interest { read: true, write: false, except: true });
            prop_assert_eq!(met, Interest { read: wanted.read, write: false, except: wanted.except });
        }
    }

    /// 重なりを除いた列は、同じ番号を持たず、元の番号を全て持つ。
    #[test]
    fn distinct_keeps_the_first_of_each(set in proptest::collection::vec(0..6u32, 0..10)) {
        let kept = distinct(&set);
        prop_assert!(kept.iter().all(|socket| set.contains(socket)) && set.iter().all(|socket| kept.contains(socket)));
        for (at, socket) in kept.iter().enumerate() {
            prop_assert_eq!(kept.iter().position(|other| other == socket), Some(at));
        }
        let firsts: Vec<_> = kept.iter().map(|socket| set.iter().position(|other| other == socket)).collect();
        prop_assert!(firsts.is_sorted());
    }

    /// 期限は秒と百万分の一秒の和の後。
    #[test]
    fn a_deadline_adds_both_parts(now in any::<u32>(), seconds in any::<i32>(), micros in any::<i32>()) {
        let now = u64::from(now);
        let got = deadline(now, (seconds, micros));
        if seconds < 0 {
            prop_assert_eq!(got, Some(now));
        } else if micros < 0 {
            prop_assert_eq!(got, None);
        } else {
            let span = u128::from(seconds.unsigned_abs()).saturating_mul(1_000_000_000).saturating_add(u128::from(micros.unsigned_abs()).saturating_mul(1000));
            prop_assert_eq!(got.map(u128::from), Some(span.saturating_add(u128::from(now))));
        }
    }
}
