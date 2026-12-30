//! メモリの状態の関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{MemoryStatus, global_memory_status, global_memory_status_ex};

const OUT: u32 = 0x1000;

struct World {
    memory: BTreeMap<u32, u8>,
    allocated: u32,
}

impl World {
    fn new(length: u32, allocated: u32) -> World {
        let mut memory: BTreeMap<u32, u8> = (OUT..).take(64).map(|at| (at, 0)).collect();
        for (at, byte) in (OUT..).zip(length.to_le_bytes()) {
            memory.insert(at, byte);
        }
        World { memory, allocated }
    }

    fn word(&mut self, offset: u32) -> u32 {
        u32::from_le_bytes(self.guest().read::<4>(Va::new(OUT.saturating_add(offset))).unwrap())
    }
}

impl MemoryStatus for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn allocated_bytes(&self) -> u32 {
        self.allocated
    }
}

proptest! {
    #[test]
    fn the_free_virtual_space_drops_by_what_is_allocated(allocated in 0_u32..0x7000_0000) {
        let mut world = World::new(0, allocated);
        prop_assert_eq!(global_memory_status(&mut world, (Va::new(OUT),)), Ok(Answer::new(0)));
        prop_assert_eq!(world.word(0), 32);
        prop_assert_eq!(world.word(28), 0x7FFE_0000_u32.saturating_sub(allocated));
        let mut extended = World::new(64, allocated);
        prop_assert_eq!(global_memory_status_ex(&mut extended, (Va::new(OUT),)), Ok(Answer::new(1)));
        prop_assert_eq!(extended.word(48), 0x7FFE_0000_u32.saturating_sub(allocated));
    }

    #[test]
    fn another_length_is_refused(length in any::<u32>().prop_filter("64 の外", |length| *length != 64)) {
        let mut world = World::new(length, 0);
        let refused = global_memory_status_ex(&mut world, (Va::new(OUT),));
        prop_assert_eq!(refused, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        prop_assert_eq!(world.word(4), 0);
    }
}
