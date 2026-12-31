//! 共有メモリの組の性質。

use crate::userns::Global;
use proptest::prelude::*;

use super::*;
use crate::ipc::PRIVATE;

const fn visit(process: u32, time: u64) -> Visit {
    Visit { process, time }
}

const fn opening(key: u32, flags: u32, size: u64) -> Opening {
    Opening { get: Get { key, flags, most: MOST_SEGMENTS }, size, memory: 1 << 30 }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// 消す印の組は、最後の対応づけが外れるまで番号で引ける。
    #[test]
    fn segments_live_until_the_last_detach(size in 1_u64..100_000, opened in 1_u64..5, time in 1_u64..1000) {
        let owner = Credentials { user: Global::new(5), group: Global::new(5) };
        let other = Credentials { user: Global::new(6), group: Global::new(6) };
        let mut segments = Segments::default();
        let id = segments.open(opening(7, 0o1600, size), owner, visit(1, time)).unwrap();
        prop_assert_eq!(segments.open(opening(7, 0, size), owner, visit(2, time)), Ok(id));
        prop_assert_eq!(segments.open(opening(7, 0, size.wrapping_add(1)), owner, visit(2, time)), Err(Errno::Invalid));
        prop_assert_eq!(segments.reserved(), segments.span(id).unwrap());
        let found = segments.attaching(id, Access { write: true, execute: false }, owner).unwrap();
        prop_assert!(found.span >= size && found.span % 4096 == 0 && found.span.wrapping_sub(size) < 4096);
        prop_assert_eq!(found.key, 7);
        prop_assert_eq!(segments.attaching(id, Access { write: false, execute: false }, other), Err(Errno::Access));
        let attached = Change { opened, closed: 0 };
        let destroyed = segments.changed(id, attached, visit(1, time));
        prop_assert!(!destroyed);
        let one = Change { opened: 0, closed: 1 };
        prop_assert_eq!(segments.lock(id, Locking { locked: true, lockable: false }, owner), Err(Errno::NotPermitted));
        prop_assert_eq!(segments.lock(id, Locking { locked: true, lockable: true }, other), Err(Errno::NotPermitted));
        prop_assert_eq!(segments.lock(id, Locking { locked: true, lockable: true }, owner), Ok(()));
        prop_assert_eq!(segments.remove(id, other), Err(Errno::NotPermitted));
        prop_assert_eq!(segments.remove(id, owner), Ok(false));
        prop_assert_eq!(segments.open(opening(7, 0, 1), owner, visit(2, time)), Err(Errno::NoEntry));
        for closed in 1..opened {
            let destroyed = segments.changed(id, one, visit(1, time));
            prop_assert!(!destroyed, "{closed}");
        }
        let destroyed = segments.changed(id, one, visit(1, time));
        prop_assert!(destroyed);
        prop_assert!(segments.is_empty());
        let doomed = segments.open(opening(PRIVATE, 0o600, size), owner, visit(1, time)).unwrap();
        prop_assert_eq!(segments.settle(&[(doomed, Change { opened: 1, closed: 0 })], visit(1, time)), Vec::<u32>::new());
        prop_assert_eq!(segments.remove(doomed, owner), Ok(false));
        prop_assert_eq!(segments.settle(&[(doomed, Change { opened: 0, closed: 1 })], visit(1, time)), vec![doomed]);
    }

    /// 新しい組の大きさと旗の断り方。
    #[test]
    fn new_segments_are_refused(user in 0_u32..2) {
        let caller = Credentials { user: Global::new(user), group: Global::new(1) };
        let mut segments = Segments::default();
        prop_assert_eq!(segments.open(opening(PRIVATE, 0o600, 0), caller, visit(1, 1)), Err(Errno::Invalid));
        prop_assert_eq!(segments.open(opening(PRIVATE, 0o600, 2 << 30), caller, visit(1, 1)), Err(Errno::NoMemory));
        prop_assert!(segments.open(opening(PRIVATE, 0o10600, 2 << 30), caller, visit(1, 1)).is_ok());
        let huge = if user == 0 { Errno::NoMemory } else { Errno::NotPermitted };
        prop_assert_eq!(segments.open(opening(PRIVATE, 0o4600, 4096), caller, visit(1, 1)), Err(huge));
    }
}
