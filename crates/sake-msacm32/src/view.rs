//! core の形の関数が借りる状態。

use sake_msacm32_core::calls::Naming;
use sake_msacm32_core::state::handles::Handles;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;

use super::Msacm32;

/// 表だけを借りる。
pub(crate) fn handles<'a>(ctx: &'a mut Ctx<'_, '_, Msacm32>) -> &'a mut Handles {
    &mut ctx.dll_mut().handles
}

/// ハンドルを書き出す関数の借りる状態。
pub(crate) fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Msacm32>) -> Naming<'a> {
    let process = ctx.process();
    let (msacm32, _, env) = ctx.parts();
    Naming { guest: Guest::new(env, process), handles: &msacm32.handles }
}
