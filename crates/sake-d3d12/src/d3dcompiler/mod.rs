//! シェーダーのコンパイラ (d3dcompiler_47.dll): シェーダーの入れ物 (DXBC) から部品を取り出し・剥がし・置く関数と、Direct3D の
//! どの DLL も結果のバイト列を渡すのに使う ID3DBlob ([`blob`])、入れ物の中身を答える D3DReflect ([`reflect`])。
//!
//! 入れ物を確かめる規則 ([`container`]) と部品の選び方 ([`part`]) は純粋な関数で、Windows 実機の出力 (guest/d3dparts.golden・
//! d3dstrip.golden・d3dbox.golden) で確かめる。D3DReflect は、本体 ([`program`])・反映の情報 ([`resources`])・署名 ([`signature`]) を
//! 純粋な関数で読んで一つにまとめ ([`reflection`])、ゲストのオブジェクト ([`pieces`]) として答える。

mod api;
pub(crate) mod blob;
pub mod cases;
mod compiling;
mod container;
#[cfg(kani)]
use sake_shader::body;
use sake_user32::desk::Desk;
use sake_shader::{disassemble, part, preprocess, program, reflection, resources, signature};
mod disassembling;
mod files;
mod needs;
mod pieces;
mod preprocessing;
#[cfg(kani)]
mod proofs;
pub(crate) mod reflect;
pub(crate) mod task;
pub mod vtables;

use sake_save::Save;
use sake::win::leaf::Continues;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::end::End;
use sake::win::ole32::com::Counted;

use self::blob::Blob;

/// d3dcompiler_47.dll の状態。
#[derive(Debug, Default, Save)]
pub struct D3dcompiler {
    /// 作った ID3DBlob。
    #[save(1)]
    blobs: Counted<Blob>,
    /// 作った反映。
    #[save(2)]
    reflections: reflect::Reflections,
}

sake::win::leaf::leaf!(D3dcompiler, D3dcompiler, continues task::Task, over Desk, interfaces &vtables::INTERFACES);

impl Continues for D3dcompiler {
    fn returned(ctx: &mut Ctx<'_, '_, D3dcompiler>, next: task::Task, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        task::returned(ctx, next, result, contents)
    }
}

/// この DLL の関数の表。win/d3dcompiler/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
    &compiling::APIS,
    &disassembling::APIS,
    &files::APIS,
    &preprocessing::APIS,
    &reflect::APIS,
];

impl sake::win::ctx::SetsLastError for D3dcompiler {}
