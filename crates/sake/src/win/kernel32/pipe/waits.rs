//! 名前のパイプの空きを待つこと (kernel32 の WaitNamedPipeA・WaitNamedPipeW)。
//!
//! 待つスレッドは、その名前のパイプの一つが相手を待つ段階になるか、サーバーの端が全て閉じるか、時間が過ぎるまで
//! 止まる。どちらも、同じ名前を待つ全てのスレッドが一度に済む (Windows 実機 guest/npopen.golden)。

pub use sake_kernel32_core::pipe::table::{Waiter, Waiters};
use sake_kernel32_core::pipe::flow;
use super::{Host, ending};
use crate::end::End;
use crate::host::FoldedPath;
use crate::win::env::Env;
use crate::win::kernel32::Kernel32;

/// [`flow::stir`]。
///
/// # Errors
///
/// 起こせなければ `End`。
pub fn stir(dll: &mut Kernel32, env: &mut Env<'_>, name: &FoldedPath) -> Result<(), End> {
    flow::stir(&mut Host { dll, env }, name).map_err(ending)
}
