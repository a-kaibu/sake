//! Direct2D (d2d1.dll)。
//!
//! オブジェクトを作らない関数 (行列・三角関数・ベクトルの長さ・色空間) は、引数のビットから結果のビットへの純粋な
//! 関数で、値は Windows 実機の出力 (guest/d2dmath.golden) と全てのビットで照らす。

mod api;
mod color;
mod matrix;
#[cfg(kani)]
mod proofs;
mod single;

use crate::win::ctx::DllState;
use crate::win::{Core, Windows};

/// d2d1.dll の状態 (オブジェクトを作らない関数は状態を持たない)。
#[derive(Debug, Default)]
pub struct D2d1;

impl DllState for D2d1 {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.d2d1, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.d2d1
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::D2d1`] の [`crate::win::api::Dll::tables`])。win/d2d1/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];
