//! システムの命令。値は OS が決めるので、命令の前の状態のまま止まる。

use sake_isa::{Addr64, Bus};

use super::{Ctx, Done, Exit, linear};
use crate::inst::{SystemDestination, SystemOp};
use crate::state::{DescriptorRequest, RegRef, StoreTo, Stored, SystemStore, Width};

/// 実行の統括が OS の値で終える命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemRequest {
    /// SGDT・SIDT・SLDT・STR・SMSW ([`crate::Cpu::finish_system_store`])。
    Store(SystemStore),
    /// LAR・LSL・VERR・VERW ([`crate::Cpu::finish_descriptor_query`])。
    Query(DescriptorRequest),
}

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// システムの命令を、OS に渡す要求にして止める。
    pub(super) fn system(&mut self, op: SystemOp) -> Result<Done, Exit> {
        let next = self.next.rip;
        let request = match op {
            SystemOp::StoreTable { table, dst } => {
                SystemRequest::Store(SystemStore { what: Stored::Table(table), to: StoreTo::Memory(linear(self.old, next, dst)), next })
            }
            SystemOp::StoreRegister { register, width, dst } => {
                let to = match dst {
                    SystemDestination::Register(reg) => StoreTo::Register(reg, width),
                    SystemDestination::Memory(mem) => StoreTo::Memory(linear(self.old, next, mem)),
                };
                SystemRequest::Store(SystemStore { what: Stored::Register(register), to, next })
            }
            SystemOp::Query { query, width, dst, selector } => {
                let [low, high, ..] = self.read(Width::W16, selector)?.to_le_bytes();
                SystemRequest::Query(DescriptorRequest { query, selector: u16::from_le_bytes([low, high]), dst: RegRef::Low(dst), width, next })
            }
        };
        Err(Exit::System(request))
    }
}
