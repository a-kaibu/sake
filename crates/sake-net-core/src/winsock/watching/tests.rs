//! 通信の表を通した記録を、到着した量と読んだ量だけを数える模型と比べる。

use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ProcessId, TimerId};
use proptest::prelude::*;

use super::Effect;
use crate::inet::{Endpoint, Transport};
use crate::winsock::Machine;
use crate::winsock::network::{Kind, Selection, Target};
use crate::winsock::stream::{BUFFERED, Connected, Dial, Failure, REFUSAL};

const LISTENER: u8 = 0;
const CLIENT: u8 = 1;
const SERVED: u8 = 9;

fn target(slot: u32) -> Target {
    let issuer = InstanceId::new(1);
    Target { process: ProcessId::saved(1, NonZeroU32::MIN, issuer), object: ObjectId::saved(slot, NonZeroU32::MIN, issuer) }
}

fn here(port: u16) -> Endpoint {
    Endpoint { address: [127, 0, 0, 1], port }
}

fn listening(port: u16) -> Machine<u8> {
    let mut machine: Machine<u8> = Machine::default();
    machine.bind(LISTENER, Transport::Stream, here(port)).expect("bind");
    machine.listen(LISTENER, Transport::Stream, 8).expect("listen");
    machine
}

fn connected(port: u16) -> Machine<u8> {
    let mut machine = listening(port);
    machine.connect(CLIENT, Dial { to: here(port), now: 0 }).expect("connect");
    let accepted = machine.accept(LISTENER, Transport::Stream).expect("accept");
    machine.adopt(SERVED, accepted);
    machine
}

fn signals(machine: &mut Machine<u8>, wanted: Target) -> usize {
    machine.take_signals().into_iter().filter(|&signal| signal == wanted).count()
}

proptest! {
    /// データが届くか、読んだ後に残りがあるときだけ、記録に無かった FD_READ が合図する。
    #[test]
    fn reading_signals_only_while_bytes_are_left(port in 1..u16::MAX, steps in proptest::collection::vec((any::<bool>(), 1..64usize), 1..24)) {
        let mut machine = connected(port);
        let event = target(1);
        machine.event_select(SERVED, Transport::Stream, Some(Selection { target: event, mask: Kind::Read.bit() }), 0);
        prop_assert!(machine.event_selected(SERVED));
        prop_assert_eq!(signals(&mut machine, event), 0);
        let (mut left, mut recorded) = (0usize, false);
        for (sends, length) in steps {
            if sends {
                prop_assert_eq!(machine.send(CLIENT, &vec![0; length]), Ok(length));
                left = left.saturating_add(length);
                prop_assert_eq!(signals(&mut machine, event), usize::from(!recorded));
                recorded = true;
            } else if left != 0 {
                let mut out = vec![0; length];
                let read = machine.receive(SERVED, &mut out, false).expect("recv");
                left = left.saturating_sub(read);
                machine.event_read(SERVED);
                recorded = left != 0;
                prop_assert_eq!(signals(&mut machine, event), usize::from(recorded));
            }
        }
        let taken = machine.event_take(SERVED, 0);
        prop_assert_eq!(taken.events, if recorded { Kind::Read.bit() } else { 0 });
        prop_assert_eq!(machine.event_take(SERVED, 0).events, 0);
    }

    /// 受け付けは残りがあれば合図し直し、受け付けたソケットは選び方を引き継いで書けると知らせる。
    #[test]
    fn accepting_hands_the_selection_on(port in 1..u16::MAX, clients in 1..6u8) {
        let mut machine = listening(port);
        let event = target(1);
        let mask = Kind::Accept.bit() | Kind::Write.bit();
        machine.event_select(LISTENER, Transport::Stream, Some(Selection { target: event, mask }), 0);
        prop_assert_eq!(machine.take_effects(), vec![Effect::Retain(event)]);
        for client in 0..clients {
            machine.connect(CLIENT.saturating_add(client), Dial { to: here(port), now: 0 }).expect("connect");
            prop_assert_eq!(signals(&mut machine, event), usize::from(client == 0));
        }
        for client in 0..clients {
            let accepted = machine.accept(LISTENER, Transport::Stream).expect("accept");
            let child = client.saturating_add(100);
            machine.adopt(child, accepted);
            machine.event_accepted(LISTENER, child, 0);
            let left = clients.saturating_sub(client).saturating_sub(1);
            let effects = machine.take_effects();
            let told = effects.iter().filter(|&&effect| effect == Effect::Signal(event)).count();
            prop_assert_eq!(told, usize::from(left != 0).saturating_add(1));
            prop_assert!(effects.contains(&Effect::Retain(event)));
            prop_assert!(machine.event_selected(child));
            prop_assert_eq!(machine.event_take(child, 0).events, Kind::Write.bit());
        }
    }

    /// 詰まった send の後は、相手が読んで空くと FD_WRITE を記録し直す。
    #[test]
    fn room_after_a_full_send_is_recorded(port in 1..u16::MAX) {
        let mut machine = connected(port);
        let event = target(1);
        machine.event_select(CLIENT, Transport::Stream, Some(Selection { target: event, mask: Kind::Write.bit() }), 0);
        prop_assert_eq!(machine.event_take(CLIENT, 0).events, Kind::Write.bit());
        prop_assert_eq!(machine.send(CLIENT, &vec![0; BUFFERED]), Ok(BUFFERED));
        machine.event_blocked(CLIENT);
        machine.take_effects();
        prop_assert_eq!(signals(&mut machine, event), 0);
        let mut out = vec![0; BUFFERED];
        prop_assert_eq!(machine.receive(SERVED, &mut out, false), Ok(BUFFERED));
        prop_assert_eq!(signals(&mut machine, event), 1);
        prop_assert_eq!(machine.event_take(CLIENT, 0).events, Kind::Write.bit());
    }

    /// 断られる接続は、その時刻のタイマを一つ頼み、閉じればタイマを捨ててイベントを放す。
    #[test]
    fn a_refused_connect_arms_one_alarm(port in 1..u16::MAX, now in 0..u64::MAX / 2, closed_first in any::<bool>()) {
        let mut machine: Machine<u8> = Machine::default();
        let event = target(1);
        let issuer = InstanceId::new(1);
        let timer = TimerId::saved(1, NonZeroU32::MIN, issuer);
        machine.event_select(CLIENT, Transport::Stream, Some(Selection { target: event, mask: Kind::Connect.bit() }), now);
        let failed = machine.connect(CLIENT, Dial { to: here(port), now });
        let at = now.saturating_add(REFUSAL);
        prop_assert_eq!(failed, Ok(Connected::FailedAt { at, failure: Failure::Refused }));
        machine.fail_later(CLIENT, at, Failure::Refused);
        machine.observe(now);
        machine.observe(now);
        let alarms: Vec<u64> = machine.take_effects().into_iter().filter_map(|effect| match effect {
            Effect::Alarm { number, target, at } if target == event => Some((number, at)),
            Effect::Retain(_) | Effect::Release(_) | Effect::Signal(_) | Effect::Lower(_) | Effect::Alarm { .. } | Effect::Cancel(_) => None,
        }).map(|(number, when)| { assert_eq!(when, at); number }).collect();
        prop_assert_eq!(alarms.len(), 1);
        let Some(&number) = alarms.first() else { return Ok(()) };
        if closed_first {
            machine.close(CLIENT);
            machine.event_alarmed(number, timer);
            let effects = machine.take_effects();
            prop_assert!(effects.contains(&Effect::Release(event)));
            prop_assert!(effects.contains(&Effect::Cancel(timer)));
        } else {
            machine.event_alarmed(number, timer);
            machine.observe(at);
            prop_assert_eq!(signals(&mut machine, event), 1);
            let taken = machine.event_take(CLIENT, at);
            prop_assert_eq!(taken.events, Kind::Connect.bit());
            prop_assert_eq!(taken.codes.get(Kind::Connect.index()), Some(&10061));
            machine.close(CLIENT);
            prop_assert!(machine.take_effects().contains(&Effect::Cancel(timer)));
        }
    }

    /// 終わったプロセスの頼みは残らない。
    #[test]
    fn an_ended_process_asks_for_nothing(port in 1..u16::MAX) {
        let mut machine = connected(port);
        let event = target(1);
        machine.event_select(SERVED, Transport::Stream, Some(Selection { target: event, mask: 63 }), 0);
        machine.close(SERVED);
        machine.event_ended(event.process);
        prop_assert_eq!(machine.take_effects(), Vec::new());
    }
}
