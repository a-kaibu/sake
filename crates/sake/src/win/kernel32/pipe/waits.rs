//! 名前のパイプの空きを待つこと (kernel32 の WaitNamedPipeA・WaitNamedPipeW)。
//!
//! 待つスレッドは、その名前のパイプの一つが相手を待つ段階になるか、サーバーの端が全て閉じるか、時間が過ぎるまで
//! 止まる。どちらも、同じ名前を待つ全てのスレッドが一度に済む (Windows 実機 guest/npopen.golden)。

use kome::SignalOp;

pub use sake_kernel32_core::pipe::table::{Waiter, Waiters};
use crate::end::End;
use crate::host::FoldedPath;
use crate::win::env::Env;
use crate::win::kernel32::Kernel32;

/// `name` のパイプの段階か数が変わった。空いたか無くなったら、待っている全てのスレッドを起こす。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 空きも、名前が無くなることも、待っている全てのスレッドの答えになる @test(sake::guests npopen::the_default_host_matches_windows)
pub fn stir(dll: &mut Kernel32, env: &mut Env<'_>, name: &FoldedPath) -> Result<(), End> {
    let pipes = &mut dll.pipes;
    if pipes.waiters.is_empty() {
        return Ok(());
    }
    let Some(answer) = pipes.vacancy(name) else { return Ok(()) };
    let mut woken = Vec::new();
    for (thread, waiter) in &pipes.waiters.asleep {
        if waiter.name == *name {
            woken.push((*thread, waiter.process, waiter.signal));
        }
    }
    for (thread, process, signal) in woken {
        pipes.waiters.asleep.remove(&thread);
        pipes.waiters.told.insert(thread, answer);
        env.kernel.signal(process, signal, SignalOp::Set(1))?;
    }
    Ok(())
}

