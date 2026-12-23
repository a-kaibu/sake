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
use sake_vector::{arc, blend, chord, color, cover, dash, dashed, figure, fine, flat, form, frame, image, marks, matrix, paint, path, pen, picture, queue, rail, ramp, scan, scene, smooth, strip, stroke, tile, widen};
mod bitmap;
mod brush;
pub mod cases;
mod draw;
mod drawn;
mod factory;
mod geometry;
mod ids;
mod needs;
mod object;
#[cfg(kani)]
mod proofs;
mod sink;
mod state;
mod style;
mod target;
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

impl From<sake_vector::Refusal> for cases::D2d1Case {
    fn from(refusal: sake_vector::Refusal) -> Self {
        match refusal {
            sake_vector::Refusal::GradientPosition => cases::D2d1Case::GradientPosition,
            sake_vector::Refusal::LongDashes => cases::D2d1Case::LongDashes,
            sake_vector::Refusal::UnmeasuredFormat => cases::D2d1Case::UnmeasuredFormat,
            sake_vector::Refusal::UnpaintedFormat => cases::D2d1Case::UnpaintedFormat,
            sake_vector::Refusal::WideDrawing => cases::D2d1Case::WideDrawing,
            sake_vector::Refusal::WideSampling => cases::D2d1Case::WideSampling,
        }
    }
}
