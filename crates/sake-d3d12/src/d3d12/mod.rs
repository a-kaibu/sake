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

use sake_save::Save;
use std::collections::BTreeMap;

use crate::d3dcompiler::D3dcompiler;
use sake::win::ole32::com::Counted;

use self::object::Object;

/// d3d12.dll の状態。
#[derive(Debug, Default, Save)]
pub struct D3d12 {
    /// 作ったオブジェクト (始めのポインタの番地から)。
    #[save(1)]
    objects: Counted<Object>,
    /// ポインタの番地から、そのオブジェクトの始めのポインタの番地。
    #[save(2)]
    faces: BTreeMap<u32, u32>,
    /// 生きている装置の始めのポインタ (装置はプロセスに一つ)。
    #[save(3)]
    device: Option<u32>,
    /// 装置を作れる水準で D3D12CreateDevice を呼んだことがあるか (作れない水準の最後のエラーを決める)。
    #[save(4)]
    warmed: bool,
}

sake::win::leaf::leaf!(D3d12, D3d12, beside D3dcompiler, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。win/d3d12/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for D3d12 {}
