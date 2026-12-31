use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ProcessNumber;
use sake_winapi::guest::{Guest, ProcessId, Va};

use super::{Running, process_id_to_session_id};
use crate::testing::process;

const OUT: u32 = 0x1000;

struct World {
    memory: BTreeMap<u32, u8>,
    process: ProcessId,
}

impl Running for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.process)
    }

    fn running(&self) -> Vec<u32> {
        vec![0x40]
    }
}

proptest! {
    /// 一覧の番号はコンソール、`System` と `Registry` はサービス、他は失敗して何も書かない。
    #[test]
    fn known_processes_get_their_session(id in prop_oneof![Just(0x40_u32), Just(4), Just(0x64), 0_u32..0x80]) {
        let (_kernel, process) = process();
        let mut world = World { memory: BTreeMap::new(), process };
        world.memory.extend((OUT..).take(4).map(|at| (at, 0xEE)));
        let answer = process_id_to_session_id(&mut world, (ProcessNumber(id), Va::new(OUT)));
        let session = match id & !3 {
            0x40 => Some(1_u8),
            4 | 0x64 => Some(0),
            _ => None,
        };
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(u32::from(session.is_some())));
        prop_assert_eq!(world.memory.get(&OUT), Some(&session.unwrap_or(0xEE)));
    }
}
