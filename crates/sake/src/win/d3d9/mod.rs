//! Direct3D 9: d3d9.dll の `Direct3DCreate9` と、IDirect3D9・IDirect3DDevice9・資源の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`super::ole32::com`]) で、その番地から状態を引く。アダプターへの問い
//! ([`adapter`]) は Windows 実機 (guest/d3d9caps.golden) の答えから作った表を引く。CPU が Lock できる資源の中身はゲストの
//! メモリに、できない面の中身はホストのメモリに置く ([`image`])。

mod adapter;
mod bind;
mod bits;
mod block;
mod buffer;
pub mod cases;
mod chain;
mod clear;
use sake_shader::validate as code;
mod constants;
mod copy;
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
mod rendertarget;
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
pub(in crate::win) mod validator;
pub mod vtables;

use std::collections::BTreeMap;

use super::d3d::{D3D_OK, INVALIDCALL, NOTFOUND};

/// d3d9.dll の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct D3d9 {
    /// COM の区画の番地からオブジェクトへ。
    objects: BTreeMap<u32, object::Object>,
    /// Direct3DCreate9 が版を受けたことがあるか。
    accepted: bool,
    /// Direct3DCreate9 が版を拒んだことがあるか。
    refused: bool,
    /// D3DPERF_EndEvent が計測の道具を探したか。
    tool_sought: bool,
    /// CreateDevice が装置を作ったことがあるか。
    device_made: bool,
}

impl crate::win::ctx::DllState for D3d9 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.d3d9, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.d3d9
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::D3d9`] の [`crate::win::api::Dll::tables`])。win/d3d9/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 3] = [
    &factory::APIS,
    &perf::APIS,
    &validator::APIS,
];

impl crate::win::ctx::SetsLastError for D3d9 {}
