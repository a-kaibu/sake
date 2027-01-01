//! 表の行が文脈から借りる状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d3d12_core::compiler::blob::{Blobs, State};
use sake_d3d12_core::compiler::reflect::{Reflections, State as Reflecting};
use sake_d3d12_core::compiler::source::Program;
use sake::win::word::Word;

use super::D3dcompiler;

/// プログラムの番地の幅。
const fn width(ctx: &Ctx<'_, '_, D3dcompiler>) -> Word {
    if ctx.view().is_wide() { Word::Wide } else { Word::Narrow }
}

/// ID3DBlob の表だけ。
pub(super) fn blobs<'a>(ctx: &'a mut Ctx<'_, '_, D3dcompiler>) -> &'a mut Blobs {
    &mut ctx.dll_mut().blobs
}

/// ゲストのメモリだけ。
pub(super) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, D3dcompiler>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}

/// ID3DBlob の表とゲストのメモリ。
pub(super) fn calls<'a>(ctx: &'a mut Ctx<'_, '_, D3dcompiler>) -> State<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    State { blobs: &mut dll.blobs, guest: Guest::new(env, process) }
}

/// 反映の表だけ。
pub(super) fn reflections<'a>(ctx: &'a mut Ctx<'_, '_, D3dcompiler>) -> &'a mut Reflections {
    &mut ctx.dll_mut().reflections
}

/// 反映の表とゲストのメモリ。
pub(super) fn reflecting<'a>(ctx: &'a mut Ctx<'_, '_, D3dcompiler>) -> Reflecting<'a> {
    let word = width(ctx);
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Reflecting { reflections: &mut dll.reflections, guest: Guest::new(env, process), word }
}

/// ゲストのメモリと番地の幅。
pub(super) fn program<'a>(ctx: &'a mut Ctx<'_, '_, D3dcompiler>) -> Program<'a> {
    let word = width(ctx);
    Program { guest: guest(ctx), word }
}
