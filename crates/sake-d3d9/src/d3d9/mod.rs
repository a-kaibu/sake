//! Direct3D 9: d3d9.dll の `Direct3DCreate9` と、IDirect3D9・IDirect3DDevice9・資源の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`sake::win::ole32::com`]) で、その番地から状態を引く。アダプターへの問い
//! ([`adapter`]) は Windows 実機 (guest/d3d9caps.golden) の答えから作った表を引く。CPU が Lock できる資源の中身はゲストの
//! メモリに、できない面の中身はホストのメモリに置く ([`image`])。

mod adapter;
mod bind;
mod block;
mod buffer;
pub mod cases;
mod chain;
mod clear;
use sake_user32::desk::Desk;
use sake_save::Save;
use sake_shader::validate as code;
mod constants;
mod copy;
mod cube;
mod declaration;
mod depth;
mod device;
mod draw;
mod factory;
mod fixed;
mod form;
mod gamma;
mod image;
mod indexed;
mod level;
mod needs;
mod numbered;
mod object;
mod perf;
mod present;
#[cfg(kani)]
mod proofs;
mod query;
mod rendertarget;
mod reset;
mod resource;
mod scale;
mod scene;
mod settle;
mod shader;
mod state;
mod stretch;
mod surface;
mod texture;
mod update;
pub(crate) mod validator;
mod volume;
pub mod vtables;

use std::collections::BTreeMap;

use sake_d3d9_core::common::{D3D_OK, INVALIDCALL, NOTFOUND};

/// d3d9.dll の状態 (プロセスの [`sake::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct D3d9 {
    /// COM の区画の番地からオブジェクトへ。
    #[save(1)]
    objects: BTreeMap<u32, object::Object>,
    /// Direct3DCreate9 が版を受けたことがあるか。
    #[save(2)]
    accepted: bool,
    /// Direct3DCreate9 が版を拒んだことがあるか。
    #[save(3)]
    refused: bool,
    /// D3DPERF_EndEvent が計測の道具を探したか。
    #[save(4)]
    tool_sought: bool,
    /// CreateDevice が装置を作ったことがあるか。
    #[save(5)]
    device_made: bool,
}

sake::win::leaf::leaf!(D3d9, D3d9, over Desk, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。win/d3d9/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &factory::APIS,
    &perf::APIS,
    &validator::APIS,
];

impl sake::win::ctx::SetsLastError for D3d9 {}
