//! 表の行が文脈から借りる状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d3d12_core::calls::State;
use sake_d3d12_core::object::Runtime;

use super::D3d12;

/// d3d12.dll の状態だけ。
pub(super) fn runtime<'a>(ctx: &'a mut Ctx<'_, '_, D3d12>) -> &'a mut Runtime {
    &mut ctx.dll_mut().runtime
}

/// ゲストのメモリだけ。
pub(super) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, D3d12>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}

/// d3d12.dll の状態とゲストのメモリ。
pub(super) fn calls<'a>(ctx: &'a mut Ctx<'_, '_, D3d12>) -> State<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    State { runtime: &mut dll.runtime, guest: Guest::new(env, process) }
}
