use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Capacity, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::MemoryCountersOut;
use sake_winapi::step::{Answer, Halt};

use super::{Counting, INSUFFICIENT, get_process_memory_info};
use crate::handles::Object;
use crate::memory::counters::{Shrink, Usage};

const OUT: u32 = 0x1000;
/// プロセスのハンドルと、プロセスでないハンドル。
const PROCESS: Handle = Handle(0x40);
const OTHER: Handle = Handle(0x44);

struct World {
    memory: BTreeMap<u32, u8>,
    access: u32,
    mapped: u64,
    usage: Usage,
}

impl Counting for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        match handle {
            PROCESS => Some(Object::Process(self.access)),
            OTHER => Some(Object::Null),
            _ => None,
        }
    }

    fn mapped(&mut self) -> Result<u64, Halt> {
        Ok(self.mapped)
    }

    fn usage(&self) -> Usage {
        self.usage
    }
}

proptest! {
    /// 短い入れ物、プロセスでないハンドル、無い権利の順に失敗し、失敗は何も書かない。成功は、外す前の最大も含む量を書く。
    #[test]
    fn the_first_reason_to_fail_wins(size in 0_u32..80, handle in prop_oneof![Just(u32::MAX), Just(PROCESS.0), Just(OTHER.0), 0_u32..0x80], query: bool, mapped in 0_u32..1 << 30, gone in 0_u32..1 << 30) {
        let access = if query { 0x400 } else { 0x10 };
        let mut usage = Usage::default();
        let peak = mapped.saturating_add(gone);
        usage.note(Shrink { before: u64::from(peak), after: u64::from(mapped) });
        let mut world = World { memory: (OUT..).take(80).map(|at| (at, 0xEE)).collect(), access, mapped: u64::from(mapped), usage };
        let answer = get_process_memory_info(&mut world, (Handle(handle), MemoryCountersOut::narrow(Va::new(OUT)), Capacity(size)));
        let error = if size < 40 {
            Some(INSUFFICIENT)
        } else if handle != u32::MAX && handle != PROCESS.0 {
            Some(WinError::INVALID_HANDLE)
        } else if handle == PROCESS.0 && !query {
            Some(WinError::ACCESS_DENIED)
        } else {
            None
        };
        prop_assert_eq!(answer, Ok(error.map_or(Answer::new(1), |error| Answer::fail(error, 0))));
        let written = world.memory.values().filter(|&&byte| byte != 0xEE).count();
        if error.is_some() {
            prop_assert_eq!(written, 0);
        } else {
            let mut fields = [0; 16];
            world.guest().read_into(Va::new(OUT), &mut fields).unwrap();
            prop_assert_eq!(fields.get(8..12), Some(&peak.to_le_bytes()[..]));
            prop_assert_eq!(fields.get(12..16), Some(&mapped.to_le_bytes()[..]));
        }
    }
}
