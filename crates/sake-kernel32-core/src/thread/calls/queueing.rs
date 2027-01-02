//! スレッドに手続きを積む関数 (kernel32 の `QueueUserAPC`)。測った規則は guest/apcwait.golden。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_winapi::args::{Handle, Param};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::refused;
use super::running::{Aimed, Running, aimed};
use crate::cases::Kernel32Case;
use crate::handles::Object;
use crate::word::{FALSE, TRUE};

/// THREAD_SET_CONTEXT (手続きを積む権利)。
const SET_CONTEXT: u32 = 0x10;

/// 手続きを積む関数の触る所。
pub trait Queueing: Running {
    /// スレッド `thread` の列の終わりに、`data` を渡す手続き `routine` を積む。始まっていないスレッドは手続きから始め、
    /// 警告可能に待っているスレッドは起こす。
    ///
    /// # Errors
    /// kome の失敗と、スレッドの状態が無い内部の障害。
    fn queue(&mut self, thread: ThreadId, routine: Va, data: Param) -> Result<(), Halt>;
}

/// `QueueUserAPC(手続き, スレッド, 値)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルと、[`aimed`] の拒むハンドルは扱わない使い方
/// - 後: 疑似ハンドルか THREAD_SET_CONTEXT を持つハンドルの動いているスレッドの列に積み、最後のエラーを変えずに TRUE。スレッドが警告可能に待っていれば、待ちを解いて手続きを呼ぶ。始まっていないスレッドは開始関数の前に呼ぶ。権利が無ければ ERROR_ACCESS_DENIED、終わったスレッドは ERROR_GEN_FAILURE、スレッドでないハンドルか無いハンドルは ERROR_INVALID_HANDLE で 0 @test(only_a_living_thread_takes_a_routine) @test(sake::guests apcwait::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn queue_user_apc(state: &mut dyn Queueing, (routine, handle, data): (Va, Handle, Param)) -> Result<Answer, Halt> {
    if matches!(state.object(handle), Some(Object::ChildThread(_))) {
        return Err(refused(Kernel32Case::ChildThreadApc));
    }
    let current = state.current();
    let error = match aimed(state, current, handle, SET_CONTEXT)? {
        Aimed::Live(thread) => {
            state.queue(thread, routine, data)?;
            return Ok(Answer::new(TRUE));
        }
        Aimed::Exited => WinError::GEN_FAILURE,
        Aimed::Forbidden => WinError::ACCESS_DENIED,
        Aimed::NotThread => WinError::INVALID_HANDLE,
    };
    Ok(Answer::fail(error, FALSE))
}
