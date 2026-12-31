use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Handle};
use sake_winapi::guest::{Guest, ProcessId, Va};

use super::{HandleFlags, get_handle_information, set_handle_information};
use crate::testing::process;

const OUT: u32 = 0x1000;

struct World {
    memory: BTreeMap<u32, u8>,
    process: ProcessId,
    inherit: bool,
}

impl HandleFlags for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.process)
    }

    fn inherited(&self, handle: Handle) -> Option<bool> {
        (handle.0 == 4).then_some(self.inherit)
    }

    fn set_inherited(&mut self, _: Handle, inherit: bool) {
        self.inherit = inherit;
    }
}

proptest! {
    /// 置いた旗は読み戻せ、変えない指定と無いハンドルは何も変えない。
    #[test]
    fn set_flags_read_back(mask in 0_u32..2, value: u32, start: bool) {
        let (_kernel, id) = process();
        let mut world = World { memory: BTreeMap::new(), process: id, inherit: start };
        world.memory.extend((OUT..).take(4).map(|at| (at, 0xEE)));
        prop_assert!(set_handle_information(&mut world, (Handle(8), Flags(mask), Flags(value))).is_err());
        prop_assert!(set_handle_information(&mut world, (Handle(4), Flags(mask), Flags(value))).is_ok());
        prop_assert!(get_handle_information(&mut world, (Handle(4), Va::new(OUT))).is_ok());
        let expected = if mask == 0 { start } else { value & 1 == 1 };
        prop_assert_eq!(world.memory.get(&OUT), Some(&u8::from(expected)));
    }
}
