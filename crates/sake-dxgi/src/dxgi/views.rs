//! 処理の関数に渡す、状態の借用。

use sake::win::ctx::Ctx;
use sake_d3d11_core::lives::Objects;
use sake_d3d11_core::object::Kind;
use sake_d3d11_core::object::describing::Described;
use sake_winapi::guest::Guest;

use super::Dxgi;

/// オブジェクトの表とゲストのメモリ。
pub(crate) fn described<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> Described<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Described { objects: &dll.objects, guest: Guest::new(env, process) }
}

/// 書き換えるオブジェクトの表。
pub(crate) fn objects<'a>(ctx: &'a mut Ctx<'_, '_, Dxgi>) -> &'a mut Objects<Kind> {
    &mut ctx.dll_mut().objects
}
