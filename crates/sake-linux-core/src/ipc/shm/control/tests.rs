//! `shmctl` の命令と構造体の性質。

use crate::userns::Global;
use proptest::prelude::*;

use super::*;
use crate::ipc::shm::{Change, Opening, Visit};
use crate::ipc::{Get, Ownership, PRIVATE};

fn number(record: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(record.get(at..).and_then(<[u8]>::first_chunk).copied().unwrap())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// 命令の番号。
    #[test]
    fn commands_are_numbered(command in 0_u32..32) {
        let known = [0, 1, 2, 3, 11, 12, 13, 14, 15].contains(&command);
        prop_assert_eq!(Command::requested(command).is_ok(), known);
    }

    /// どの並びでも、大きさと持ち主が構造体に現れる。
    #[test]
    fn states_round_trip_through_every_layout(size in 1_u64..1_000_000, user in 1_u32..1000, resident in 0_u64..100) {
        let caller = Caller { user: Global::new(user), group: Global::new(user), capable: user == 0 };
        let mut segments = Segments::default();
        let get = Get { key: PRIVATE, flags: 0o600, most: MOST_SEGMENTS };
        let id = segments.open(Opening { get, size, memory: 1 << 30, backing: crate::ipc::shm::Backing(0) }, caller, Visit { process: 9, time: 3 }).unwrap();
        for layout in [Layout::Old, Layout::Narrow, Layout::Wide, Layout::Padded] {
            let (answer, record) = segments.described(id, Command::Stat, layout, caller, View::INITIAL, crate::pidns::View::INITIAL).unwrap();
            prop_assert_eq!(answer, 0);
            prop_assert_eq!(record.len(), self::size(layout));
            let at = match layout {
                Layout::Old => 16,
                Layout::Narrow => 36,
                Layout::Wide | Layout::Padded => 48,
            };
            prop_assert_eq!(u64::from(number(&record, at)), size);
            prop_assert_eq!(layout.ownership(&record).unwrap(), Ownership { user, group: user, mode: 0o600 });
            prop_assert_eq!(segments.limits(layout).0, segments.usage(layout, resident).0);
            prop_assert_eq!(number(&segments.usage(layout, resident.wrapping_mul(4096)).1, 0), 1);
        }
        prop_assert_eq!(segments.configure(id, Ownership { user, group: user, mode: 0o640 }, caller, View::INITIAL, 4), Ok(()));
        let grown = Change { opened: 1, closed: 0 };
        let destroyed = segments.changed(id, grown, Visit { process: 9, time: 5 });
        prop_assert!(!destroyed);
        prop_assert_eq!(segments.described(id, Command::ByPlace, Layout::Wide, caller, View::INITIAL, crate::pidns::View::INITIAL).unwrap().0, id);
    }
}
