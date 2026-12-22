//! X3DAudio: 聴き手と音源の位置から、話者ごとの音量・減衰・ドップラーの比を求める計算。
//!
//! 再頒布の x3daudio1_7.dll と、Windows に付く xaudio2_8.dll・xaudio2_9.dll の三つの DLL が同じ関数を持つ。手順は同じで、
//! 途中の値を丸める所が違う ([`build::Build`])。返す値は Windows 実機の出力 (guest/x3dplace.golden・guest/x3dscene.golden) で確かめる。

mod api;
pub(in crate::win) mod build;
pub(in crate::win) mod calculate;
pub mod cases;
mod cones;
mod curves;
mod layout;
mod matrix;
#[cfg(kani)]
mod proofs;
mod scene;
mod work;

use crate::win::ctx::DllState;
use crate::win::{Core, Windows};

/// X3DAudio の状態。計算の素は全てアプリのハンドルと構造体にあり、DLL は何も覚えない。
#[derive(Debug, Default)]
pub struct X3daudio;

impl DllState for X3daudio {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.x3daudio1_7, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.x3daudio1_7
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::X3daudio1_7`] の [`crate::win::api::Dll::tables`])。win/x3daudio1_7/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];
