//! 試験で使う、置いたバイトだけが読み書きできるゲストのメモリ。

use kome::ProcessId;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Access, Cause, MemFault, Memory, Va};
use sake_winapi::step::Halt;

/// 置いたバイトだけが読み書きできるメモリ。
#[derive(Default)]
pub struct Placed(pub BTreeMap<u32, u8>);

fn fault(addr: u32, access: Access) -> Halt {
    Halt::Fault(MemFault { addr, access, cause: Cause::NotPresent })
}

impl Memory for Placed {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        for (next, slot) in (at.get()..).zip(into) {
            *slot = *self.0.get(&next).ok_or_else(|| fault(next, Access::Read))?;
        }
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        for (next, byte) in (at.get()..).zip(bytes) {
            *self.0.get_mut(&next).ok_or_else(|| fault(next, Access::Write))? = *byte;
        }
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}
