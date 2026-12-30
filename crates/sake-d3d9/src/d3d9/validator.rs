//! シェーダーの検査の窓口 (Direct3DShaderValidatorCreate9 の IDirect3DShaderValidator9) の表。処理は
//! [`sake_d3d9_core::d3d9::validator::calls`]。

use super::made::calling;
use sake::win::api::{Api, api};
use sake_d3d9_core::d3d9::validator::calls::CreateValidator;

/// 検査の関数。
pub static APIS: [Api; 1] = [
    api!(D3d9, "Direct3DShaderValidatorCreate9", narrow step(calling) CreateValidator),
];
