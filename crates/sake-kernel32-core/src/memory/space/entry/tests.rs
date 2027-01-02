//! 仮想メモリの関数の入口の性質。

use sake_winapi::args::Protection;
use sake_winapi::portable::ByteSize;
use sake_winapi::args::Number;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{BasicInfo, VirtualMemory, flush_instruction_cache, virtual_query};
use crate::memory::space::calls::{Asked, Unprotected};
use crate::testing::process;

const OUT: u32 = 0x1000;

/// 確保の規則を持たない仮想メモリ。
pub(crate) struct One {
    pub(crate) memory: BTreeMap<u32, u8>,
    pub(crate) process: kome::ProcessId,
    /// 変える前の権限。
    pub(crate) old: u32,
    /// `protect` に頼まれた権限。
    pub(crate) protected: Vec<u32>,
    /// ページを留めているか。
    pub(crate) held: bool,
}

impl VirtualMemory for One {
    fn alloc(&mut self, asked: Asked) -> Result<Result<u32, WinError>, Halt> {
        Ok(Ok(asked.addr))
    }

    fn free(&mut self, _: Va, _: ByteSize, _: Number) -> Result<Result<(), WinError>, Halt> {
        Ok(Ok(()))
    }

    fn query(&mut self, addr: u32) -> Result<Result<BasicInfo, WinError>, Halt> {
        Ok(Ok(BasicInfo { base: addr, allocation: 0, allocation_protect: 0, size: 0, state: 0, protect: 0, kind: 0 }))
    }

    fn protect(&mut self, _: Va, _: ByteSize, protect: Protection) -> Result<Result<u32, Unprotected>, Halt> {
        self.protected.push(protect.0);
        Ok(Ok(self.old))
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.process)
    }
}

proptest! {
    #[test]
    fn a_query_is_refused_or_written(addr in any::<u32>(), length in 0_u32..40, mapped in any::<bool>()) {
        let (_, id) = process();
        let memory = if mapped { (OUT..OUT.wrapping_add(BasicInfo::LEN)).map(|at| (at, 0)).collect() } else { BTreeMap::default() };
        let mut state = One { memory, process: id, old: 4, protected: Vec::new(), held: false };
        let got = virtual_query(&mut state, (Va::new(addr), Va::new(OUT), DataLength(length)))?;
        let short = length < BasicInfo::LEN;
        prop_assert_eq!(got.error == Some(WinError::BAD_LENGTH), short);
        prop_assert_eq!(got.error.is_some(), short || !mapped);
        prop_assert_eq!(got.value == BasicInfo::LEN, !short && mapped);
        let flushed = flush_instruction_cache(&mut state, (Handle(addr), Va::new(addr), DataLength(length)))?;
        prop_assert_eq!(flushed.value, 1);
    }
}
