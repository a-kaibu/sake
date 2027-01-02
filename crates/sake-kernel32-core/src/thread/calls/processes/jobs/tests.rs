//! どのプロセスもジョブに入っていない。

use kome::ProcessId;
use proptest::prelude::*;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{super::Processes, is_process_in_job};
use crate::handles::Object;
use crate::testing::{self, Bytes};
use crate::thread::access::CURRENT_PROCESS;
use crate::thread::affinity::Mask;
use crate::word::{FALSE, TRUE};

struct Lone {
    process: ProcessId,
    memory: Bytes,
}

impl Processes for Lone {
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
        Err(Halt::Refused(super::JobCase::JobHandle.into()))
    }

    fn confine(&mut self, _: ProcessId, _: Mask) -> Result<(), Halt> {
        Err(Halt::Refused(super::JobCase::JobHandle.into()))
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }
}

proptest! {
    /// 自分のプロセスは入っていない。無いハンドルは ERROR_INVALID_HANDLE、ジョブのハンドルは扱わない。
    #[test]
    fn no_process_is_in_a_job(process in 0x100_u32..0x200, job in 1_u32..0x100) {
        let (_, own) = testing::process();
        let mut state = Lone { process: own, memory: Bytes::default() };
        let out = Va::new(0x1000);
        state.guest().write(out, &TRUE.to_le_bytes())?;
        prop_assert_eq!(is_process_in_job(&mut state, (CURRENT_PROCESS, Handle(0), out))?, Answer::new(TRUE));
        prop_assert_eq!(state.guest().words::<1>(out)?, [FALSE]);
        prop_assert_eq!(is_process_in_job(&mut state, (Handle(process), Handle(0), out))?, Answer::fail(WinError::INVALID_HANDLE, FALSE));
        prop_assert!(is_process_in_job(&mut state, (CURRENT_PROCESS, Handle(job), out)).is_err());
    }
}
