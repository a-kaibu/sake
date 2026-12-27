//! 処理の関数の試験で共に使う道具。

use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId};

/// ゲストのメモリを読み書きする 32 ビットのプロセス。
pub(crate) fn process() -> ProcessId {
    let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
    kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap().0
}
