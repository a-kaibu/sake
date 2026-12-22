//! シェーダーのコンパイラ (d3dcompiler_47.dll): Direct3D のどの DLL も結果のバイト列を渡すのに使う ID3DBlob ([`blob`])。

mod api;
pub(in crate::win) mod blob;
pub mod cases;
mod needs;
#[cfg(kani)]
mod proofs;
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
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];

impl crate::win::ctx::SetsLastError for D3dcompiler {}
