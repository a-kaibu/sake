//! 試験で使う kome のプロセス。

use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Access, Cause, MemFault, Memory, Va};
use sake_winapi::step::Halt;

/// プロセスが一つある kome。
pub fn process() -> (Kernel, ProcessId) {
    let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
    let process = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap().0;
    (kernel, process)
}

/// 同じ kome の二つ目のプロセス。
pub fn another(kernel: &mut Kernel) -> ProcessId {
    kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap().0
}

/// 置いた番地だけが読めるメモリ。
#[derive(Default)]
pub struct Bytes(BTreeMap<u32, u8>);

impl Bytes {
    /// `at` から `bytes` を置く。
    pub fn put(&mut self, at: u32, bytes: &[u8]) {
        for (next, byte) in (at..).zip(bytes) {
            self.0.insert(next, *byte);
        }
    }
}

impl Bytes {
    /// `at` に置いたバイト。
    pub fn byte(&self, at: u32) -> Option<u8> {
        self.0.get(&at).copied()
    }
}

impl Memory for Bytes {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        for (next, slot) in (at.get()..).zip(into) {
            *slot = *self.0.get(&next).ok_or(Halt::Fault(MemFault { addr: next, access: Access::Read, cause: Cause::NotPresent }))?;
        }
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.put(at.get(), bytes);
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}
