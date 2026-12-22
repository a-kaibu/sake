//! D3DX 9 (d3dx9_35.dll): シェーダーの文を組み立てる `D3DXAssembleShader` と、結果の ID3DXBuffer。
//!
//! 組み立ての規則 ([`asm`]) は文のバイト列から語と知らせへの純粋な関数で、返す値と知らせの文は Windows 実機の出力
//! (guest/asmps10.golden) で確かめる。

mod api;
mod asm;
pub mod cases;
mod math;
mod needs;
#[cfg(kani)]
mod proofs;
pub mod vtables;

use crate::win::ctx::DllState;
use crate::win::ole32::com::Counted;
use crate::win::{Core, Windows};

/// ID3DXBuffer の中身 (プロセスのヒープのブロック)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Blob {
    /// ブロックの先頭。
    data: u32,
    /// バイト数。
    size: u32,
}

impl Blob {
    /// 番地 `data` の `len` バイトの中身。
    ///
    /// # 契約
    /// - 拒む: 長さが 32 ビットに収まらなければ `None`
    /// - 後: 番地と長さがそのまま GetBufferPointer と GetBufferSize の答えになる中身 @test(sake::guests asmps10::the_default_host_matches_windows) @kani(d3dx_blob_answers)
    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (確かめて載せるだけ)
    #[flux_rs::spec(fn(u32, usize) -> Option<Blob>)]
    fn holding(data: u32, len: usize) -> Option<Blob> {
        u32::try_from(len).ok().map(|size| Blob { data, size })
    }
}

/// d3dx9_35.dll の状態。
#[derive(Debug, Default)]
pub struct D3dx9 {
    /// 作った ID3DXBuffer。
    blobs: Counted<Blob>,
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
