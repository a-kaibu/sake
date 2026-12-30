//! D3DXCreateBuffer と D3DXAssembleShader の表。処理は [`sake_d3dx9_core::calls`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::float::thread;
use sake_d3dx9_core::calls::*;

use super::D3dx9;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 2] = [
    api!(D3dx9, "D3DXCreateBuffer", narrow step(buffers) CreateBuffer),
    api!(D3dx9, "D3DXAssembleShader", narrow step(buffers) AssembleShader),
];

/// ゲストのメモリと、組み立てを呼んだ印を貸す。
fn buffers<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Buffers<'a> {
    let (d3dx9, guest, _) = thread::with_memory(ctx);
    Buffers { guest, assembled: &mut d3dx9.assembled }
}
