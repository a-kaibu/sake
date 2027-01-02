//! `msgctl` の命令と構造体の性質。

use crate::userns::View;
use crate::userns::Global;
use proptest::prelude::*;

use super::*;
use crate::ipc::{Get, Ownership};

const OWNER: Caller = Caller { user: Global::new(1000), group: Global::new(1000), capable: false };

#[test]
fn commands_follow_the_way() {
    use Command::{AnyByPlace, ByPlace, Limits, Remove, Set, Stat, Usage};
    use Layout::{Narrow, Old, Wide};
    assert_eq!(Command::requested(2, Way::Wide), Ok(Stat(Wide)));
    assert_eq!(Command::requested(0x102, Way::Wide), Err(Errno::Invalid));
    assert_eq!(Command::requested(2, Way::Multiplexed), Ok(Stat(Old)));
    assert_eq!(Command::requested(0x102, Way::Multiplexed), Ok(Stat(Narrow)));
    assert_eq!(Command::requested(0x100, Way::Multiplexed), Ok(Remove));
    assert_eq!(Command::requested(0x102, Way::Direct), Ok(ByPlace(Narrow)));
    assert_eq!(Command::requested(0x100, Way::Direct), Err(Errno::Invalid));
    assert_eq!(Command::requested(0x101, Way::Direct), Err(Errno::Invalid));
    assert_eq!(Command::requested(0x103, Way::Direct), Ok(Limits));
    assert_eq!(Command::requested(0x10c, Way::Direct), Ok(Usage));
    assert_eq!(Command::requested(13, Way::Direct), Ok(AnyByPlace(Narrow)));
    assert_eq!(Command::requested(1, Way::Direct), Ok(Set(Narrow)));

    let mut queues = Queues::default();
    let id = queues.open(Get { key: 9, flags: 0o1600, most: 4 }, OWNER, 3).unwrap();
    let other = Caller { user: Global::new(5), group: Global::new(5), capable: false };
    assert_eq!(queues.described(id, Stat(Narrow), other, View::INITIAL, crate::pidns::View::INITIAL), Err(Errno::Access));
    assert_eq!(queues.described(id, AnyByPlace(Narrow), other, View::INITIAL, crate::pidns::View::INITIAL).map(|(found, record)| (found, record.len())), Ok((id, 88)));
    assert_eq!(queues.described(id, Stat(Wide), OWNER, View::INITIAL, crate::pidns::View::INITIAL).map(|(found, record)| (found, record.len())), Ok((0, 120)));
    assert_eq!(queues.described(id, Remove, OWNER, View::INITIAL, crate::pidns::View::INITIAL), Err(Errno::Invalid));
    let settings = Settings { ownership: Ownership { user: 1000, group: 1000, mode: 0o640 }, capacity: 10 };
    assert_eq!(queues.configure(id, settings, other, View::INITIAL, 4), Err(Errno::NotPermitted));
    assert_eq!(queues.configure(id, Settings { capacity: CAPACITY + 1, ..settings }, OWNER, View::INITIAL, 4), Err(Errno::NotPermitted));
    assert_eq!(queues.configure(id, Settings { ownership: Ownership { user: u32::MAX, group: 0, mode: 0 }, ..settings }, OWNER, View::INITIAL, 4), Err(Errno::Invalid));
    assert_eq!(queues.configure(id, settings, OWNER, View::INITIAL, 4), Ok(()));
    let (highest, limits) = queues.limits(false);
    assert_eq!((highest, take::<4>(&limits, 0), take::<4>(&limits, 16)), (id, Ok(512_000_u32.to_le_bytes()), Ok(32_000_u32.to_le_bytes())));
    assert_eq!(take::<4>(&queues.limits(true).1, 0), Ok(1_u32.to_le_bytes()));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// どの並びでも、書いた様子の持ち主と権限と長さを `IPC_SET` で読み戻せる。
    #[test]
    fn settings_round_trip_through_every_layout(mode in 0_u32..0o1000, capacity in 1_u64..CAPACITY, user in 0_u32..60_000) {
        let mut queues = Queues::default();
        let caller = Caller { user: Global::new(user), group: Global::new(user), capable: user == 0 };
        let id = queues.open(Get { key: 0, flags: mode, most: 4 }, caller, 3).unwrap();
        let wanted = Settings { ownership: Ownership { user, group: user, mode }, capacity };
        queues.configure(id, wanted, caller, View::INITIAL, 4).unwrap();
        let (highest, usage) = queues.limits(true);
        prop_assert_eq!((highest, take::<4>(&usage, 0)), (id, Ok(1_u32.to_le_bytes())));
        for layout in [Layout::Old, Layout::Narrow, Layout::Wide, Layout::Padded] {
            let described = queues.described(id, Command::AnyByPlace(layout), caller, View::INITIAL, crate::pidns::View::INITIAL);
            prop_assert_eq!(described, Ok((id, state(layout, queues.table.get(id).unwrap(), View::INITIAL, crate::pidns::View::INITIAL))));
            let record = state(layout, queues.table.get(id).unwrap(), View::INITIAL, crate::pidns::View::INITIAL);
            prop_assert_eq!(record.len(), size(layout));
            prop_assert_eq!(settings(layout, &record), Ok(wanted));
            prop_assert_eq!(settings(layout, &record[..4]), Err(Errno::BadAddress));
        }
    }
}
