use proptest::prelude::*;

use super::{Queue, Received, Reply, REPLY_BYTES};
use crate::errno::Errno;
use crate::seccomp::{Data, Listeners};

const DATA: Data = Data { number: 39, architecture: 3, pointer: 0x1000, arguments: [1, 2, 3, 4, 5, 6] };

fn response(id: u64, value: u64, error: i32, flags: u32) -> [u8; REPLY_BYTES] {
    let mut bytes = [0; REPLY_BYTES];
    let words = id.to_le_bytes().into_iter().chain(value.to_le_bytes()).chain(error.to_le_bytes()).chain(flags.to_le_bytes());
    for (to, from) in bytes.iter_mut().zip(words) {
        *to = from;
    }
    bytes
}

proptest! {
    #[test]
    fn replies_are_parsed(id: u64, value in prop_oneof![Just(0_u64), any::<u64>()], error in prop_oneof![Just(0_i32), any::<i32>()], flags in prop_oneof![Just(0_u32), Just(1), any::<u32>()]) {
        let expected = if flags > 1 || (flags == 1 && (error != 0 || value != 0)) {
            Err(Errno::Invalid)
        } else if flags == 1 {
            Ok((id, Reply::Continues))
        } else {
            Ok((id, Reply::Returns(if error == 0 { value } else { i64::from(error).cast_unsigned() })))
        };
        prop_assert_eq!(Reply::parsed(response(id, value, error, flags)), expected);
    }

    #[test]
    fn notices_move_through_their_states(first: u64, thread: u32, orphaned: bool) {
        let mut queue = Queue::new(first, false);
        prop_assert_eq!(queue.receive(), Ok(Received::Waits));
        let id = queue.post(thread, DATA);
        prop_assert_eq!((id, queue.ready()), (first, (true, false)));
        prop_assert_eq!(queue.answer(id, Reply::Continues), Err(Errno::InProgress));
        prop_assert_eq!(queue.sent(id), Err(Errno::InProgress));
        prop_assert_eq!(queue.receive(), Ok(Received::Notice { id, thread, data: DATA }));
        prop_assert_eq!(queue.ready(), (false, true));
        prop_assert_eq!(queue.sent(id), Ok(thread));
        prop_assert_eq!(queue.answered(id), None);
        queue.put_back(id);
        prop_assert_eq!(queue.ready(), (true, false));
        prop_assert_eq!(queue.receive(), Ok(Received::Notice { id, thread, data: DATA }));
        prop_assert_eq!(queue.answer(id, Reply::Returns(7)), Ok(()));
        prop_assert_eq!(queue.answer(id, Reply::Returns(8)), Err(Errno::InProgress));
        prop_assert_eq!((queue.answered(id), queue.ready()), (Some(Reply::Returns(7)), (false, false)));
        queue.withdraw(id);
        prop_assert_eq!(queue.answer(id, Reply::Continues), Err(Errno::NoEntry));
        prop_assert_eq!(queue.sent(id), Err(Errno::NoEntry));
        // 受け取る前に取り下げた知らせの分は、起こせる数に残る。
        let other = queue.post(thread, DATA);
        prop_assert_ne!(other, id);
        queue.retain(|asker, notice| asker == thread && notice == other);
        prop_assert_eq!(queue.ready(), (true, false));
        queue.retain(|_, _| false);
        prop_assert_eq!(queue.receive(), Err(Errno::NoEntry));
        prop_assert_eq!(queue.receive(), Ok(Received::Waits));
        if orphaned {
            queue.orphan();
            prop_assert_eq!(queue.receive(), Err(Errno::NoEntry));
        }
        prop_assert_eq!(queue.hung(), orphaned);
    }

    #[test]
    fn received_notices_may_wait_killably(killable: bool, flags: u64) {
        let mut queue = Queue::new(0, killable);
        let id = queue.post(1, DATA);
        prop_assert!(!queue.waits_killably(id));
        prop_assert_eq!(queue.receive(), Ok(Received::Notice { id, thread: 1, data: DATA }));
        prop_assert_eq!(queue.waits_killably(id), killable);
        prop_assert_eq!(queue.set_flags(flags), if flags > 1 { Err(Errno::Invalid) } else { Ok(()) });
    }

    #[test]
    fn listeners_are_numbered_apart(count in 1usize..8, closed in 0usize..8) {
        let mut listeners = Listeners::default();
        let ids: Vec<u64> = (0..count).map(|_| listeners.open(false)).collect();
        let firsts: Vec<u64> = ids.iter().filter_map(|id| listeners.get_mut(*id).map(|queue| queue.post(1, DATA))).collect();
        prop_assert_eq!(firsts.len(), count);
        prop_assert!(firsts.windows(2).all(|pair| pair[0] != pair[1]));
        if let Some(id) = ids.get(closed) {
            listeners.close(*id);
            prop_assert!(listeners.get_mut(*id).is_none());
        }
        prop_assert_eq!(listeners.numbers().count(), ids.iter().filter(|id| ids.get(closed) != Some(*id)).count());
    }
}
