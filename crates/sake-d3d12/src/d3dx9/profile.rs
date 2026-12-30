//! D3DXCheckVersion と装置のプロファイルの名前の関数の表 (処理は [`sake_d3dx9_core::calls`])。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::float::thread;
use sake_d3dx9_core::calls::*;

use super::shader::memory;
use super::D3dx9;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 3] = [
    api!(D3dx9, "D3DXCheckVersion", narrow pure(memory) check_version),
    api!(D3dx9, "D3DXGetPixelShaderProfile", narrow step(naming) PixelProfile),
    api!(D3dx9, "D3DXGetVertexShaderProfile", narrow step(naming) VertexProfile),
];

/// ゲストのメモリと名前の置き場を貸す。
fn naming<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Naming<'a> {
    let (d3dx9, guest, _) = thread::with_memory(ctx);
    Naming { guest, names: &mut d3dx9.names }
}
