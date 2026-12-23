//! シェーダーのコンパイラ (d3dcompiler_47.dll): シェーダーの入れ物 (DXBC) から部品を取り出し・剥がし・置く関数と、Direct3D の
//! どの DLL も結果のバイト列を渡すのに使う ID3DBlob ([`blob`])、入れ物の中身を答える D3DReflect ([`reflect`])。
//!
//! 入れ物を確かめる規則 ([`container`]) と部品の選び方 ([`part`]) は純粋な関数で、Windows 実機の出力 (guest/d3dparts.golden・
//! d3dstrip.golden・d3dbox.golden) で確かめる。D3DReflect は、本体 ([`program`])・反映の情報 ([`resources`])・署名 ([`signature`]) を
//! 純粋な関数で読んで一つにまとめ ([`reflection`])、ゲストのオブジェクト ([`pieces`]) として答える。

mod api;
pub(in crate::win) mod blob;
pub mod cases;
mod container;
#[cfg(kani)]
use sake_shader::body;
use sake_shader::{disassemble, part, preprocess, program, reflection, resources, signature};
mod disassembling;
mod files;
mod needs;
mod pieces;
mod preprocessing;
#[cfg(kani)]
mod proofs;
mod reflect;
pub(in crate::win) mod task;
pub mod vtables;

use crate::win::ctx::DllState;
use crate::win::ole32::com::Counted;
use crate::win::{Core, Windows};

use self::blob::Blob;

/// d3dcompiler_47.dll の状態。
#[derive(Debug, Default)]
pub struct D3dcompiler {
    /// 作った ID3DBlob。
    blobs: Counted<Blob>,
    /// 作った反映。
    reflections: reflect::Reflections,
}

impl DllState for D3dcompiler {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.d3dcompiler, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.d3dcompiler
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::D3dcompiler`] の [`crate::win::api::Dll::tables`])。win/d3dcompiler/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 5] = [
    &api::APIS,
    &disassembling::APIS,
    &files::APIS,
    &preprocessing::APIS,
    &reflect::APIS,
];

impl crate::win::ctx::SetsLastError for D3dcompiler {}
