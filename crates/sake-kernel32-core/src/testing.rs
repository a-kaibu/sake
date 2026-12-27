//! 試験で使う kome のプロセス。

use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId};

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
