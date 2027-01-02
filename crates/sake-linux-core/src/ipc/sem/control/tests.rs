//! `semctl` の命令と構造体の性質。

use crate::userns::View;
use crate::userns::Global;
use proptest::prelude::*;

use super::*;
use crate::ipc::{Caller, Get, Layout, Ownership};
use crate::ipc::Want;
use crate::ipc::sem::{Actor, Applied, Operating, Operation, Queues};

const OWNER: Caller = Caller { user: Global::new(1000), group: Global::new(1000), capable: false };

fn by(thread: u32) -> Actor {
    Actor { thread, process: thread, caller: OWNER, time: 5 }
}

/// 呼び方ごとの命令の読み方。
#[test]
fn commands_follow_the_way() {
    use Command::{ByPlace, Limits, Remove, Stat, Usage};
    use Layout::{Narrow, Old, Wide};
    let cases = [
        (2, Way::Wide, Ok(Stat(Wide))),
        (2, Way::Multiplexed, Ok(Stat(Old))),
        (0x102, Way::Multiplexed, Ok(Stat(Narrow))),
        (0x102, Way::Direct, Ok(ByPlace(Narrow))),
        (0x100, Way::Direct, Err(Errno::Invalid)),
        (0x10C, Way::Direct, Err(Errno::Invalid)),
        (0x103, Way::Direct, Ok(Limits)),
        (0x113, Way::Direct, Ok(Usage)),
        (0, Way::Direct, Ok(Remove)),
    ];
    for (command, way, wanted) in cases {
        assert_eq!(Command::requested(command, way), wanted, "{command:#x} {way:?}");
    }
}

/// 組の様子と持ち主の確かめ。
#[test]
fn owners_alone_configure_a_set() {
    let mut queues = Queues::default();
    let id = queues.open(Get { key: 9, flags: 0o1600, most: 4 }, 3, OWNER, 3).unwrap();
    let other = Caller { user: Global::new(5), group: Global::new(5), capable: false };
    assert_eq!(queues.described(id, Command::Stat(Layout::Narrow), other, View::INITIAL), Err(Errno::Access));
    assert_eq!(queues.described(id, Command::Stat(Layout::Wide), OWNER, View::INITIAL).map(|(found, record)| (found, record.len())), Ok((0, 88)));
    assert_eq!((queues.count(id, Want::Read, OWNER), queues.count(id, Want::Write, other)), (Ok(3), Err(Errno::Access)));
    let ownership = Ownership { user: 1000, group: 1000, mode: 0o640 };
    assert_eq!(queues.configure(id, ownership, other, View::INITIAL, 4), Err(Errno::NotPermitted));
    assert_eq!(queues.configure(id, ownership, OWNER, View::INITIAL, 4), Ok(()));
    assert_eq!(queues.limits(false).1[28..32], 20_u32.to_le_bytes());
    assert_eq!(queues.limits(true).1[36..40], 3_u32.to_le_bytes());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// どの並びでも、書いた様子の持ち主と権限を `IPC_SET` で読み戻せる。
    #[test]
    fn settings_round_trip_through_every_layout(mode in 0_u32..0o1000, user in 0_u32..60_000, count in 1_u32..5) {
        let mut queues = Queues::default();
        let caller = Caller { user: Global::new(user), group: Global::new(user), capable: user == 0 };
        let id = queues.open(Get { key: 0, flags: mode, most: 4 }, count, caller, 3).unwrap();
        for layout in [Layout::Old, Layout::Narrow, Layout::Wide, Layout::Padded] {
            let record = state(layout, queues.table.get(id).unwrap(), View::INITIAL);
            prop_assert_eq!(record.len(), size(layout));
            prop_assert_eq!(layout.ownership(&record), Ok(Ownership { user, group: user, mode }));
                        prop_assert_eq!(queues.described(id, Command::AnyByPlace(layout), caller, View::INITIAL), Ok((id, record)));
        }
        prop_assert_eq!(queues.limits(true).0, id);
    }

    /// 待つ数は止まっている操作の番号と向きで数え、値を置くと進む。
    #[test]
    fn waiters_are_counted_where_they_block(amount in 1_i16..50, extra in 0_i32..50) {
        let mut queues = Queues::default();
        let id = queues.open(Get { key: 0, flags: 0o600, most: 4 }, 2, OWNER, 3).unwrap();
        let take = Operating { set: id, operations: vec![Operation { number: 0, change: amount.saturating_neg(), flags: 0 }] };
        let zero = Operating { set: id, operations: vec![Operation { number: 1, change: 0, flags: 0 }] };
        queues.assign(Member { set: id, number: 1 }, 1, by(1)).unwrap();
        prop_assert_eq!(queues.operate(take, by(2)), Ok(Applied::Waits));
        prop_assert_eq!(queues.operate(zero, by(3)), Ok(Applied::Waits));
        prop_assert_eq!(queues.one(Member { set: id, number: 0 }, Command::Waiting, OWNER, crate::pidns::View::INITIAL), Ok(1));
        prop_assert_eq!(queues.one(Member { set: id, number: 1 }, Command::WaitingZero, OWNER, crate::pidns::View::INITIAL), Ok(1));
        prop_assert_eq!(queues.one(Member { set: id, number: 2 }, Command::Value, OWNER, crate::pidns::View::INITIAL), Err(Errno::Invalid));
        prop_assert_eq!(queues.assign(Member { set: id, number: 0 }, 32_768, by(1)), Err(Errno::Range));
        let value = i32::from(amount).saturating_add(extra);
        prop_assert_eq!(queues.assign_all(id, &[0xFF, 0xFF, 0, 0], by(4)), Err(Errno::Range));
        queues.assign(Member { set: id, number: 0 }, value, by(4)).unwrap();
        prop_assert_eq!(queues.answered(2), Some(Ok(())));
        prop_assert_eq!(queues.one(Member { set: id, number: 0 }, Command::Value, OWNER, crate::pidns::View::INITIAL), Ok(extra.unsigned_abs()));
        prop_assert_eq!(queues.one(Member { set: id, number: 0 }, Command::Process, OWNER, crate::pidns::View::INITIAL), Ok(2));
        queues.assign_all(id, &[3, 0, 0, 0], by(4)).unwrap();
        prop_assert_eq!(queues.answered(3), Some(Ok(())));
        prop_assert_eq!(queues.values(id, OWNER), Ok(vec![3, 0, 0, 0]));
    }
}
