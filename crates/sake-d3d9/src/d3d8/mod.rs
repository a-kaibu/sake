//! Direct3D 8: d3d8.dll の `Direct3DCreate8` と、IDirect3D8・IDirect3DDevice8・資源の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`sake::win::ole32::com`]) で、その番地から状態を引く ([`object`])。アダプターへの問い
//! ([`adapter`]) と状態の初めの値 ([`state`]) は Windows 実機 (guest/d3d8caps.golden・d3d8init.golden・d3d8state.golden) の答えから
//! 作った表を引く。CPU が Lock できる資源の中身はゲストのメモリに、できない面の中身はホストのメモリに置く ([`image`])。

mod adapter;
mod bind;
mod block;
mod buffer;
pub mod cases;
mod chain;
mod clear;
mod copy;
mod cursor;
mod device;
mod draw;
mod factory;
mod fixed;
mod image;
mod misc;
mod needs;
mod object;
mod process;
mod vertex_shading;
#[cfg(kani)]
mod proofs;
mod render;
mod reset;
mod resource;
mod shader;
mod shading;
mod screen;
mod settle;
mod state;
mod surface;
mod targets;
mod texture;
mod update;
pub mod vtables;

use sake_user32::desk::Desk;
use sake_save::Save;
use sake_ordered::BTreeMap;

use sake_d3d9_core::common::{D3D_OK, INVALIDCALL, NOTFOUND};

/// d3d8.dll の状態 (プロセスの [`sake::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct D3d8 {
    /// COM の区画の番地からオブジェクトへ。
    #[save(1)]
    objects: BTreeMap<u32, object::Object>,
    /// Direct3DCreate8 を呼んだことがあるか。初めの呼び出しだけが最後のエラーを 0 にする。
    #[save(2)]
    created: bool,
    #[save(3, absent = BTreeMap::new())]
    full: BTreeMap<u32, screen::Full>,
}

sake::win::leaf::leaf!(D3d8, D3d8, continues screen::Next, over Desk, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。win/d3d8/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &factory::APIS,
];

impl sake::win::ctx::SetsLastError for D3d8 {}
