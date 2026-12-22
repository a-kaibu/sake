//! Direct2D (d2d1.dll)。
//!
//! オブジェクトを作らない関数 (行列・三角関数・ベクトルの長さ・色空間) は、引数のビットから結果のビットへの純粋な
//! 関数で、値は Windows 実機の出力 (guest/d2dmath.golden) と全てのビットで照らす。
//!
//! 工場と、工場の作る図形・線の書式・描画の状態は COM のオブジェクトで、答えは guest/d2dfact.golden と照らす。
//!
//! 描画先・ブラシ・ビットマップの答えは guest/d2dtarget.golden・d2dbrush.golden・d2dbitmap.golden・d2dbegin.golden と、描いた画素は
//! ウィンドウから読み戻した guest/d2dpaint.golden と全ての画素で照らす。

mod api;
mod arc;
mod bitmap;
mod blend;
mod brush;
pub mod cases;
mod color;
mod chord;
mod cover;
mod dash;
mod dashed;
mod draw;
mod drawn;
mod factory;
mod figure;
mod fine;
mod flat;
mod form;
mod frame;
mod geometry;
mod ids;
mod image;
mod marks;
mod matrix;
mod needs;
mod object;
mod paint;
mod path;
mod pen;
mod picture;
#[cfg(kani)]
mod proofs;
mod queue;
mod rail;
mod ramp;
mod scan;
mod smooth;
mod strip;
mod scene;
mod sink;
mod state;
mod stroke;
mod style;
mod target;
mod tile;
mod widen;
pub mod vtables;

use crate::win::ctx::DllState;
use crate::win::ole32::shared::SharedObjects;
use crate::win::{Core, Windows};
use self::ids::Face;
use self::object::Object;

/// d2d1.dll の状態。
#[derive(Debug, Default)]
pub struct D2d1 {
    /// 生きているオブジェクト。
    objects: SharedObjects<Face, Object>,
    /// D2D1CreateFactory が一度でも失敗したか (最初の失敗の後だけ最後のエラーが違う)。
    refused: bool,
}

impl DllState for D2d1 {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.d2d1, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.d2d1
    }
}

impl crate::win::ctx::SetsLastError for D2d1 {}

/// この DLL の関数の表 ([`crate::win::api::Dll::D2d1`] の [`crate::win::api::Dll::tables`])。win/d2d1/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 2] = [
    &api::APIS,
    &factory::APIS,
];
