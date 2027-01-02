//! 番地からバイトへの表を、ゲストのメモリとして読み書きする。

use sake_ordered::BTreeMap;

use super::{Access, Cause, Cells, Halt, MemFault, Memory, ProcessId, Va};

/// 番地からバイトへの表の型を、ゲストのメモリにする。無い番地は触れられない。
macro_rules! memory {
    ($Table:ty) => {
        impl Memory for $Table {
            fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
                for (byte, addr) in into.iter_mut().zip(at.get()..) {
                    *byte = *self.get(&addr).ok_or(missing(addr, Access::Read))?;
                }
                Ok(())
            }

            fn store(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
                self.writable(process, at, bytes.len())?;
                for (byte, addr) in bytes.iter().zip(at.get()..) {
                    *self.get_mut(&addr).ok_or(missing(addr, Access::Write))? = *byte;
                }
                Ok(())
            }

            fn writable(&mut self, _: ProcessId, at: Va, len: usize) -> Result<(), Halt> {
                match (at.get()..).take(len).find(|addr| !self.contains_key(addr)) {
                    Some(addr) => Err(missing(addr, Access::Write)),
                    None => Ok(()),
                }
            }
        }
    };
}

memory!(BTreeMap<u32, u8>);
memory!(Cells);

/// ページの無い番地 `addr` に触れた。
const fn missing(addr: u32, access: Access) -> Halt {
    Halt::Fault(MemFault { addr, access, cause: Cause::NotPresent })
}
