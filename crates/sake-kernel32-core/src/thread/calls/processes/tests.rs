//! プロセスの割り当ての関数の性質。

use kome::ProcessId;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Handle;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{AffinityMask, Portable, WordOut};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::{Processes, get_process_affinity_mask, set_process_affinity_mask};
use crate::handles::Object;
use crate::testing;
use crate::thread::access::CURRENT_PROCESS;
use crate::thread::affinity::{Mask, PROCESSORS};

const PROCESS_OUT: u32 = 0x1000;
const SYSTEM_OUT: u32 = 0x1004;

struct One {
    process: ProcessId,
    mask: Mask,
    memory: BTreeMap<u32, u8>,
}

impl Processes for One {
    fn object(&self, _: Handle) -> Option<Object> {
        None
    }

    fn own(&self) -> ProcessId {
        self.process
    }

    fn exit_code(&self, _: ProcessId) -> Result<Option<u32>, Halt> {
        Ok(None)
    }

    fn affinity(&self, _: ProcessId) -> Result<Mask, Halt> {
        Ok(self.mask)
    }

    fn confine(&mut self, _: ProcessId, mask: Mask) -> Result<(), Halt> {
        self.mask = mask;
        Ok(())
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.process)
    }
}

fn out(at: u32) -> Result<WordOut, TestCaseError> {
    WordOut::from_slot(u64::from(at), Word::Narrow).map_err(|lost| TestCaseError::fail(format!("{lost:?}")))
}

fn read(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes([0, 1, 2, 3].map(|step| memory.get(&at.wrapping_add(step)).copied().unwrap_or(0)))
}

proptest! {
    #[test]
    fn masks_are_asked_and_set(value in 0_u64..0x40) {
        let (_, process) = testing::process();
        let whole = Mask::of(PROCESSORS).ok_or_else(|| TestCaseError::fail("全ての CPU"))?;
        let memory = (PROCESS_OUT..SYSTEM_OUT.wrapping_add(4)).map(|at| (at, 0)).collect();
        let mut state = One { process, mask: whole, memory };
        let set = set_process_affinity_mask(&mut state, (CURRENT_PROCESS, AffinityMask(value))).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let fits = value != 0 && value <= u64::from(PROCESSORS);
        prop_assert_eq!(set.value, u32::from(fits));
        let asked = get_process_affinity_mask(&mut state, (CURRENT_PROCESS, out(PROCESS_OUT)?, out(SYSTEM_OUT)?)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert_eq!(asked.value, 1);
        let expected = if fits { u64::from(read(&state.memory, PROCESS_OUT)) == value } else { read(&state.memory, PROCESS_OUT) == PROCESSORS };
        prop_assert!(expected);
        prop_assert_eq!(read(&state.memory, SYSTEM_OUT), PROCESSORS);
        let lost = get_process_affinity_mask(&mut state, (Handle(0x40), out(Va::new(0).get())?, out(SYSTEM_OUT)?)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert_eq!(lost.value, 0);
    }
}
