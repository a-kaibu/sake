//! 記録を、種類ごとの真偽値を持つ素朴な模型と比べる。

use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ProcessId};
use proptest::prelude::*;

use super::{Facts, Kind, Record, Selection, Target};

fn target() -> Target {
    let issuer = InstanceId::new(1);
    Target { process: ProcessId::saved(1, NonZeroU32::MIN, issuer), object: ObjectId::saved(1, NonZeroU32::MIN, issuer) }
}

fn facts() -> impl Strategy<Value = Facts> {
    (0usize..4, any::<bool>(), any::<bool>(), proptest::option::of(0u32..3), proptest::option::of(0u32..3))
        .prop_map(|(waiting, listening, writable, connected, closed)| Facts { waiting, listening, writable, connected, closed })
}

proptest! {
    #[test]
    fn only_new_selected_events_signal(mask in 0u32..64, all in proptest::collection::vec(facts(), 0..12), dial in any::<bool>()) {
        let target = target();
        let mut record = Record::default();
        record.select(Some(Selection { target, mask }));
        if dial {
            record.dial();
        }
        for seen in all {
            let before = record.active();
            let signal = record.observe(seen);
            prop_assert_eq!(record.active() & before, before);
            prop_assert_eq!(signal.is_some(), record.active() & !before & mask != 0);
        }
    }

    #[test]
    fn taking_leaves_what_was_not_selected(mask in 0u32..64, all in proptest::collection::vec(facts(), 0..8)) {
        let mut record = Record::default();
        record.dial();
        for seen in all {
            record.observe(seen);
        }
        let before = record.active();
        record.select(Some(Selection { target: target(), mask }));
        let taken = record.take();
        prop_assert_eq!(taken.events, before & mask);
        prop_assert_eq!(record.active(), before & !mask);
    }

    #[test]
    fn close_and_connect_are_recorded_once(all in proptest::collection::vec(facts(), 0..12)) {
        let mut record = Record::default();
        record.select(Some(Selection { target: target(), mask: 63 }));
        record.dial();
        let (mut closes, mut connects) = (0u32, 0u32);
        for seen in all {
            record.observe(seen);
            let events = record.take().events;
            closes = closes.saturating_add(u32::from(events & Kind::Close.bit() != 0));
            connects = connects.saturating_add(u32::from(events & Kind::Connect.bit() != 0));
        }
        prop_assert!(closes <= 1 && connects <= 1);
    }

    #[test]
    fn a_read_records_again_only_while_something_is_left(left in 0usize..4) {
        let mut record = Record::default();
        record.select(Some(Selection { target: target(), mask: 63 }));
        record.observe(Facts { waiting: 5, ..Facts::default() });
        record.read(left);
        prop_assert_eq!(record.active() & Kind::Read.bit() != 0, left != 0);
    }

    #[test]
    fn a_blocked_send_records_the_next_room(writable in proptest::collection::vec(any::<bool>(), 1..12)) {
        let mut record = Record::default();
        record.select(Some(Selection { target: target(), mask: Kind::Write.bit() }));
        record.observe(Facts { writable: true, ..Facts::default() });
        record.blocked();
        prop_assert_eq!(record.active(), 0);
        let mut room = false;
        for seen in writable {
            let signal = record.observe(Facts { writable: seen, ..Facts::default() });
            prop_assert_eq!(signal.is_some(), seen && !room);
            room |= seen;
            prop_assert_eq!(record.active() == Kind::Write.bit(), room);
        }
    }
}
