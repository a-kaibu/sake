//! 待っている受け手と送り手の性質。

use crate::userns::Global;
use proptest::prelude::*;

use super::*;

const OWNER: Caller = Caller { user: Global::new(1000), group: Global::new(1000), capable: false };

fn by(thread: u32) -> Sender {
    Sender { thread, caller: OWNER, now: Last { process: thread, time: 7 } }
}

fn queues() -> (Queues, u32) {
    let mut queues = Queues::default();
    let id = queues.open(Get { key: 0, flags: 0o600, most: 4 }, OWNER, 1).unwrap();
    (queues, id)
}

fn sending(queue: u32, kind: i64, length: usize) -> Sending {
    Sending { queue, message: Message { kind, text: vec![1; length] }, nowait: false }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// 届いた伝文は、合う受け手のうち先に待った方へ渡り、列に残らない。長すぎる受け手は E2BIG で抜ける。
    #[test]
    fn a_message_reaches_the_first_waiting_receiver(wanted in prop::collection::vec((0_i64..3, 0_usize..5), 1..6), kind in 1_i64..3, length in 1_usize..5) {
        let (mut queues, id) = queues();
        for (thread, &(selected, room)) in (10..).zip(&wanted) {
            let receiving = Receiving { queue: id, selection: Selection::requested(selected, 0).unwrap(), room, truncate: false, nowait: false };
            prop_assert_eq!(queues.receive(receiving, by(thread)), Ok(None));
        }
        prop_assert_eq!(queues.send(&sending(id, kind, length), by(1)), Ok(Sent::Done));
        let first = wanted.iter().position(|&(selected, room)| (selected == 0 || selected == kind) && room >= length);
        for (at, (thread, &(selected, room))) in (10..).zip(&wanted).enumerate() {
            let matches = selected == 0 || selected == kind;
            let answer = queues.handed.get(&thread).cloned();
            if Some(at) == first {
                prop_assert_eq!(answer, Some(Ok(Message { kind, text: vec![1; length] })));
            } else if matches && room < length && first.is_none_or(|first| at < first) {
                prop_assert_eq!(answer, Some(Err(Errno::ArgumentsTooLong)));
            } else {
                prop_assert_eq!(answer, None);
            }
            queues.forget(thread);
        }
        prop_assert!(queues.handed.is_empty());
        let entry = queues.table.get(id).unwrap();
        prop_assert!(queues.receivers.is_empty());
        prop_assert_eq!(entry.object.count(), usize::from(first.is_none()));
    }

    /// 空きができたら、先に待った送り手から入る。消した列を待っていた呼び出しは EIDRM。
    #[test]
    fn senders_go_in_the_order_they_waited(capacity in 1_usize..6) {
        let (mut queues, id) = queues();
        queues.table.get_mut(id).unwrap().object.capacity = sake_num::len64(capacity);
        let full = sending(id, 1, capacity);
        let one = sending(id, 2, 1);
        prop_assert_eq!(queues.send(&full, by(1)), Ok(Sent::Done));
        prop_assert_eq!(queues.send(&one, by(2)), Ok(Sent::Waits));
        prop_assert_eq!(queues.send(&one, by(3)), Ok(Sent::Waits));
        prop_assert_eq!(queues.send(&Sending { nowait: true, ..one.clone() }, by(4)), Err(Errno::Again));
        let any = Receiving { queue: id, selection: Selection::Any, room: 8, truncate: false, nowait: true };
        prop_assert!(queues.receive(any, by(5)).unwrap().is_some());
        prop_assert_eq!(queues.receive(any, by(5)), Err(Errno::NoMessage));
        prop_assert_eq!(queues.resend(by(3)), Ok(Sent::Waits));
        prop_assert_eq!(queues.resend(by(2)), Ok(Sent::Done));
        prop_assert_eq!(queues.resend(by(2)), Err(Errno::Invalid));
        prop_assert_eq!(queues.remove(id, Caller { user: Global::new(5), group: Global::new(5), capable: false }), Err(Errno::NotPermitted));
        prop_assert_eq!(queues.remove(id, OWNER), Ok(()));
        prop_assert_eq!(queues.resend(by(3)), Err(Errno::Removed));
        prop_assert_eq!(queues.send(&one, by(3)), Err(Errno::Invalid));
    }
}
