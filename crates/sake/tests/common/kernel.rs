//! kome のカーネルと、試験で使うスレッドと合図。

use kome::{AddrWidth, InstanceId, Kernel, Limits, ObjectId, PageSize, SignalMode, SignalSpec, Start, ThreadId};

/// プロセス一つとスレッド一つのあるカーネルと、互いに違う `N` 個の合図。
pub fn a_thread_and<const N: usize>() -> (Kernel, ThreadId, [ObjectId; N]) {
    let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
    let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap();
    let (thread, _) = kernel.create_thread(process, Start::Ready).unwrap();
    let signals = std::array::from_fn(|_| kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)).unwrap());
    (kernel, thread, signals)
}
