//! メモリの試験 (tests/memory.rs・tests/ledger.rs) の kome: 32 ビットのプロセス一つ。

use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId};

/// 頁の大きさ。
pub const PAGE: u64 = 1 << sake_guestmem::PAGE_BITS;

/// kome と、その中の 32 ビットのプロセス。
pub fn kernel() -> (Kernel, ProcessId) {
    let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
    let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(PAGE).unwrap()).unwrap();
    (kernel, process)
}
