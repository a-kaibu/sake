//! ゲストを動かさない試験のためのスレッド。

use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, Start, ThreadId};

/// 一つのプロセスの互いに違うスレッド。カーネルが作れなければ `None`。
#[must_use]
pub fn some_threads<const N: usize>() -> Option<[ThreadId; N]> {
    let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).ok()?;
    let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096)?).ok()?;
    let mut threads = Vec::with_capacity(N);
    for _ in 0..N {
        threads.push(kernel.create_thread(process, Start::Ready).ok()?.0);
    }
    threads.try_into().ok()
}
