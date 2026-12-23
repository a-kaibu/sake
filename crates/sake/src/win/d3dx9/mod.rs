//! D3DX 9 (d3dx9_35.dll): シェーダーの文を組み立てる `D3DXAssembleShader` 。
//!
//! 組み立ての規則 ([`asm`]) は文のバイト列から語と知らせへの純粋な関数で、返す値と知らせの文は Windows 実機の出力
//! (guest/asmps10.golden) で確かめる。

mod api;
use sake_shader::assemble as asm;
pub mod cases;
mod math;
mod needs;

use crate::win::ctx::DllState;
use crate::win::{Core, Windows};

/// d3dx9_35.dll の状態。
#[derive(Debug, Default)]
pub struct D3dx9 {
    /// 組み立てを呼んだことがあるか (初めての呼び出しだけが最後のエラーを 0 にする)。
    assembled: bool,
}

impl DllState for D3dx9 {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.d3dx9, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.d3dx9
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::D3dx9`] の [`crate::win::api::Dll::tables`])。win/d3dx9/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 2] = [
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
