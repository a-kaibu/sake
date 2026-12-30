//! シェーダーのコードを読む関数の表。処理は [`sake_d3dx9_core::calls`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::float::thread;
use sake_d3dx9_core::calls::*;
use sake_winapi::guest::Guest;

use super::D3dx9;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 6] = [
    api!(D3dx9, "D3DXFindShaderComment", narrow pure(memory) find_shader_comment),
    api!(D3dx9, "D3DXGetShaderInputSemantics", narrow pure(memory) shader_input_semantics),
    api!(D3dx9, "D3DXGetShaderOutputSemantics", narrow pure(memory) shader_output_semantics),
    api!(D3dx9, "D3DXGetShaderSamplers", narrow pure(memory) shader_samplers),
    api!(D3dx9, "D3DXGetShaderSize", narrow pure(memory) shader_size),
    api!(D3dx9, "D3DXGetShaderVersion", narrow pure(memory) shader_version),
];

/// ゲストのメモリを貸す。
pub(super) fn memory<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Guest<'a> {
    let (_, guest, _) = thread::with_memory(ctx);
    guest
}
