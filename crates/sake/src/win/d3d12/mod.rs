//! Direct3D 12 (d3d12.dll): 装置の作成、根の署名 (root signature) の直列化と読み戻し、入口が返すオブジェクト。
//!
//! 答えは GPU の無い Windows の WARP のもの (guest/d3d12dev.golden)。根の署名の規則 ([`root`]) はゲストのメモリに触れない
//! 純な関数で、ここはオブジェクトの表と最後のエラーを持つ。

mod api;
pub mod cases;
mod device;
mod needs;
mod object;
#[cfg(kani)]
mod proofs;
mod root;
pub mod vtables;

use std::collections::BTreeMap;

use crate::win::ctx::DllState;
use crate::win::ole32::com::Counted;
use crate::win::{Core, Windows};

use self::object::Object;

/// d3d12.dll の状態。
#[derive(Debug, Default)]
pub struct D3d12 {
    /// 作ったオブジェクト (始めのポインタの番地から)。
    objects: Counted<Object>,
    /// ポインタの番地から、そのオブジェクトの始めのポインタの番地。
    faces: BTreeMap<u32, u32>,
    /// 生きている装置の始めのポインタ (装置はプロセスに一つ)。
    device: Option<u32>,
    /// 装置を作れる水準で D3D12CreateDevice を呼んだことがあるか (作れない水準の最後のエラーを決める)。
    warmed: bool,
}

impl DllState for D3d12 {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.d3d12, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.d3d12
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::D3d12`] の [`crate::win::api::Dll::tables`])。win/d3d12/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];

impl crate::win::ctx::SetsLastError for D3d12 {}
