//! シェーダーのコンパイラ (d3dcompiler_47.dll): シェーダーの入れ物 (DXBC) から部品を取り出し・剥がし・置く関数と、Direct3D の
//! どの DLL も結果のバイト列を渡すのに使う ID3DBlob ([`blob`])、入れ物の中身を答える D3DReflect ([`reflect`])。
//!
//! 入れ物を確かめる規則 ([`sake_d3d12_core::compiler::container`]) と部品の選び方 ([`part`]) は純粋な関数で、Windows 実機の出力 (guest/d3dparts.golden・
//! d3dstrip.golden・d3dbox.golden) で確かめる。D3DReflect は、本体 ([`program`])・反映の情報 ([`resources`])・署名 ([`signature`]) を
//! 純粋な関数で読んで一つにまとめ ([`reflection`])、ゲストのオブジェクト ([`reflect`]) として答える。

mod api;
pub(crate) mod blob;
pub mod cases {
    //! d3dcompiler_47 の、扱わない使い方 ([`sake_d3d12_core::compiler::cases`])。
    pub use sake_d3d12_core::compiler::cases::D3dcompilerCase;
}
use sake_user32::desk::Desk;
pub(crate) mod reflect;
mod source;
mod views;
pub mod vtables;

use sake_save::Save;

use sake_d3d12_core::compiler::blob::Blobs;

/// d3dcompiler_47.dll の状態。
#[derive(Debug, Default, Save)]
pub struct D3dcompiler {
    /// 作った ID3DBlob。
    blobs: Blobs,
    /// 作った反映。
    reflections: sake_d3d12_core::compiler::reflect::Reflections,
}

sake::win::leaf::leaf!(D3dcompiler, D3dcompiler, over Desk, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。win/d3dcompiler/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
    &source::APIS,
    &reflect::APIS,
];

impl sake::win::ctx::SetsLastError for D3dcompiler {}
