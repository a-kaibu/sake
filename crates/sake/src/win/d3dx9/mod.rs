//! D3DX 9 (d3dx9_35.dll): シェーダーの文を組み立てる `D3DXAssembleShader` 。
//!
//! 組み立ての規則 ([`asm`]) は文のバイト列から語と知らせへの純粋な関数で、返す値と知らせの文は Windows 実機の出力
//! (guest/asmps10.golden) で確かめる。

use crate::win::d3dcompiler::D3dcompiler;
mod api;
use sake_shader::assemble as asm;
pub mod cases;
mod math;
mod needs;


/// d3dx9_35.dll の状態。
#[derive(Debug, Default)]
pub struct D3dx9 {
    /// 組み立てを呼んだことがあるか (初めての呼び出しだけが最後のエラーを 0 にする)。
    assembled: bool,
}

crate::win::leaf::leaf!(D3dx9, D3dx9, beside D3dcompiler);

/// この DLL の関数の表。win/d3dx9/ の下の `static APIS` を全て並べる。
static TABLES: [&[crate::win::api::Api]; 2] = [
    &api::APIS,
    &math::api::APIS,
];

impl crate::win::ctx::SetsLastError for D3dx9 {}

impl From<sake_shader::assemble::Refusal> for cases::D3dx9Case {
    fn from(refusal: sake_shader::assemble::Refusal) -> Self {
        match refusal {
            sake_shader::assemble::Refusal::UnmeasuredErrors => cases::D3dx9Case::UnmeasuredErrors,
            sake_shader::assemble::Refusal::UnmeasuredSource => cases::D3dx9Case::UnmeasuredSource,
        }
    }
}
