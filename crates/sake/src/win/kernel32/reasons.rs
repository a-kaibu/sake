//! 待機可能タイマの理由の確かめ ([`sake_kernel32_core::wait::timer::reason`]) に、呼び出しの文脈のメモリを渡す。

use sake_kernel32_core::wait::timer::reason::refusal;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼んだプロセスの番地 `reason` の理由を拒むなら、そのエラー。
///
/// # Errors
///
/// [`refusal`] の止まり方。
pub fn refused_reason(ctx: &mut Ctx<'_, '_, Kernel32>, reason: Va) -> Result<Option<WinError>, Halt> {
    let process = ctx.process();
    refusal(&mut Guest::new(ctx.env(), process), reason)
}
