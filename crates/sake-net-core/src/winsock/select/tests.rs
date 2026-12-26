//! `select` の集合の扱いの試験。

use proptest::prelude::*;

use super::{Interest, Listed, SETS, Set, Timeval, deadline};
use crate::inet::{Endpoint, Transport};
use crate::winsock::Machine;
use crate::winsock::stream::{Connected, Dial, Failure, REFUSAL};

fn listed() -> impl Strategy<Value = Listed> {
    let set = || proptest::collection::vec(0..6u32, 0..8);
    (set(), set(), set()).prop_map(|(read, write, except)| Listed { read, write, except })
}

proptest! {
    /// ソケットの状態ごとの、読める・書ける・例外の答え。
    #[test]
    fn the_machine_tells_what_is_ready(port in 1..u16::MAX, sent in 1..100usize, now in 0..u64::MAX / 2) {
        let here = Endpoint { address: [127, 0, 0, 1], port };
        let mut machine: Machine<u8> = Machine::default();
        let ready = |machine: &Machine<u8>, owner| machine.readiness(owner, Transport::Stream, now);
        let nothing = Interest::default();
        let writable = Interest { write: true, ..nothing };
        let both = Interest { read: true, write: true, except: false };
        machine.bind(0, Transport::Stream, here).expect("bind");
        machine.listen(0, Transport::Stream, 1).expect("listen");
        prop_assert_eq!(ready(&machine, 0), nothing);
        prop_assert_eq!(ready(&machine, 1), nothing);
        prop_assert_eq!(machine.connect(1, Dial { to: here, now }), Ok(Connected::Joined));
        prop_assert_eq!(ready(&machine, 0), Interest { read: true, ..nothing });
        prop_assert_eq!(ready(&machine, 1), writable);
        let accepted = machine.accept(0, Transport::Stream).expect("accept");
        machine.adopt(2, accepted);
        prop_assert_eq!(machine.send(1, &vec![0; sent]), Ok(sent));
        prop_assert_eq!(ready(&machine, 2), both);
        machine.close(1);
        prop_assert_eq!(ready(&machine, 2), both);
        prop_assert_eq!(machine.readiness(9, Transport::Datagram, now), writable);
        let at = now.saturating_add(REFUSAL);
        machine.fail_later(3, at, Failure::Refused);
        prop_assert_eq!(machine.refusal_after(3, now), Some(at));
        prop_assert_eq!(ready(&machine, 3), nothing);
        prop_assert_eq!(machine.readiness(3, Transport::Stream, at), Interest { except: true, ..nothing });
        prop_assert_eq!(machine.refusal_after(3, at), None);
    }

    /// 数えたソケットは初めて現れた順に一つずつで、問いは現れた集合と合う。
    #[test]
    fn members_keep_their_first_order(listed in listed()) {
        let members = listed.members();
        let mut order = Vec::new();
        for socket in listed.read.iter().chain(&listed.write).chain(&listed.except) {
            if !order.contains(socket) {
                order.push(*socket);
            }
        }
        let sockets: Vec<u32> = members.iter().map(|&(socket, _)| socket).collect();
        prop_assert_eq!(sockets, order);
        for (socket, wanted) in members {
            for set in SETS {
                prop_assert_eq!(wanted.of(set), listed.of(set).contains(&socket));
            }
            let met = wanted.met(Interest { read: true, write: false, except: true });
            prop_assert_eq!(met, Interest { read: wanted.read, write: false, except: wanted.except });
        }
    }

    /// 待ち表の欄の問いを集合ごとに見ると、その集合の中身が同じ数ずつある。
    #[test]
    fn the_table_holds_every_member(listed in listed()) {
        let table = listed.table();
        for set in SETS {
            let mut held: Vec<u32> = table.iter().filter(|(_, wanted)| wanted.of(set)).map(|&(socket, _)| socket).collect();
            let mut given = listed.of(set).to_vec();
            held.sort_unstable();
            given.sort_unstable();
            prop_assert_eq!(held, given);
        }
    }

    /// 残るのは答えが真のソケットの一つずつで、数の和はその数。
    #[test]
    fn chosen_keeps_what_was_met(listed in listed(), read in any::<bool>(), write in any::<bool>()) {
        let mut met = Vec::new();
        for (socket, wanted) in listed.members() {
            met.push((socket, wanted.met(Interest { read, write, except: false })));
        }
        let (chosen, total) = listed.chosen(&met);
        for (set, asked) in [(Set::Read, read), (Set::Write, write), (Set::Except, false)] {
            let mut kept = chosen.of(set).to_vec();
            let mut wanted = if asked { listed.of(set).to_vec() } else { Vec::new() };
            kept.sort_unstable();
            wanted.sort_unstable();
            wanted.dedup();
            prop_assert_eq!(kept, wanted);
        }
        prop_assert_eq!(usize::try_from(total).ok(), Some(chosen.read.iter().chain(&chosen.write).count()));
    }

    /// 期限は秒と百万分の一秒の和の後。
    #[test]
    fn a_deadline_adds_both_parts(now in any::<u32>(), seconds in any::<i32>(), micros in any::<i32>()) {
        let now = u64::from(now);
        let got = deadline(now, Timeval { seconds, micros });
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

/// Windows で測った並び (docs/measured/ws2_32.md)。読む組・書く組・例外の組と、残る書く組・例外の組。番号はソケット。
type Measured = ([&'static [u32]; 3], [&'static [u32]; 2]);

const MEASURED: [Measured; 8] = [
    ([&[1, 2, 3], &[3, 2, 1], &[]], [&[2, 3, 1], &[]]),
    ([&[1, 2, 3, 4], &[4, 3, 2, 1], &[]], [&[4, 3, 2, 1], &[]]),
    ([&[1, 2, 3], &[4, 1, 5], &[]], [&[1, 4, 5], &[]]),
    ([&[1, 2, 3], &[4, 3, 5], &[]], [&[4, 3, 5], &[]]),
    ([&[1, 2, 3, 4], &[9, 1, 8, 3], &[]], [&[1, 3, 9, 8], &[]]),
    ([&[], &[1, 1, 2, 1], &[]], [&[1, 2], &[]]),
    ([&[], &[0], &[1, 0]], [&[0], &[0, 1]]),
    ([&[], &[], &[2, 1, 0]], [&[], &[2, 1, 0]]),
];

#[test]
fn chosen_follows_the_measured_order() {
    let all = Interest { read: true, write: true, except: true };
    for ([read, write, except], after) in MEASURED {
        let listed = Listed { read: read.to_vec(), write: write.to_vec(), except: except.to_vec() };
        let met: Vec<_> = listed.members().into_iter().map(|(socket, wanted)| (socket, wanted.met(all))).collect();
        let (chosen, _) = listed.chosen(&met);
        assert_eq!([chosen.write.as_slice(), chosen.except.as_slice()], after);
    }
}
