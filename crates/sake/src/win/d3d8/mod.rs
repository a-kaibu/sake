//! Direct3D 8: d3d8.dll の `Direct3DCreate8` と、IDirect3D8・IDirect3DDevice8・資源の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`super::ole32::com`]) で、その番地から状態を引く ([`object`])。アダプターへの問い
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
mod pipeline;
mod process;
#[cfg(kani)]
mod proofs;
mod render;
mod reset;
mod resource;
mod shader;
mod shading;
mod settle;
mod state;
mod surface;
mod targets;
mod texture;
mod update;
pub mod vtables;

use std::collections::BTreeMap;

use super::d3d::{D3D_OK, INVALIDCALL, NOTFOUND};

/// d3d8.dll の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct D3d8 {
    /// COM の区画の番地からオブジェクトへ。
    objects: BTreeMap<u32, object::Object>,
    /// Direct3DCreate8 を呼んだことがあるか。初めの呼び出しだけが最後のエラーを 0 にする。
    created: bool,
}

impl crate::win::ctx::DllState for D3d8 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.d3d8, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.d3d8
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::D3d8`] の [`crate::win::api::Dll::tables`])。win/d3d8/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &factory::APIS,
];

impl crate::win::ctx::SetsLastError for D3d8 {}
