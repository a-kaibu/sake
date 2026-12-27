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
use sake_user32::desk::Desk;
use sake_save::Save;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake_vector::{blend, color, cover, figure, form, image, marks, matrix, paint, path, picture, queue, ramp, scene, stroke};
mod bitmap;
mod brush;
pub mod cases;
mod context;
mod dc;
mod device;
mod draw;
mod drawn;
mod factory;
mod geometry;
pub(crate) mod needs;
mod object;
#[cfg(kani)]
mod proofs;
mod sink;
mod state;
mod straight;
mod style;
mod surface;
mod target;
mod present;
pub mod vtables;
mod window;
mod layout;
mod text;
mod wic;

use crate::dxgi::Dxgi;
use sake::win::ole32::shared::SharedObjects;
use sake_d2d1_core::interfaces::Face;
use self::object::Object;

/// d2d1.dll の状態。
#[derive(Debug, Default, Save)]
pub struct D2d1 {
    /// 生きているオブジェクト。
    #[save(1)]
    objects: SharedObjects<Face, Object>,
    /// D2D1CreateFactory が一度でも失敗したか (最初の失敗の後だけ最後のエラーが違う)。
    #[save(2)]
    refused: bool,
}

impl sake::win::ctx::SetsLastError for D2d1 {}

/// ゲストの方法を呼んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// WIC の源の方法。
    #[save(1)]
    Wic(#[save(1)] wic::Step),
    /// 文字の並びの書体の方法。
    #[save(2)]
    Text(#[save(1)] text::Step),
    /// DrawText と DrawTextLayout の呼ぶ方法。
    #[save(3)]
    Layout(#[save(1)] layout::Step),
}

impl sake::win::leaf::Continues for D2d1 {
    fn returned(ctx: &mut Ctx<'_, '_, D2d1>, next: Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        match next {
            Next::Wic(step) => wic::returned(ctx, step, result, contents),
            Next::Text(step) => text::returned(ctx, step, result, contents),
            Next::Layout(step) => layout::returned(ctx, step, result, contents),
        }
    }
}

sake::win::leaf::leaf!(D2d1, D2d1, continues Next, over Desk, beside Dxgi, settles needs::settle, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。win/d2d1/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
    &device::APIS,
    &factory::APIS,
    &straight::APIS,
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

impl From<sake_d2d1_core::Unmeasured> for cases::D2d1Case {
    fn from(what: sake_d2d1_core::Unmeasured) -> Self {
        match what {
            sake_d2d1_core::Unmeasured::Surface => cases::D2d1Case::UnmeasuredSurface,
            sake_d2d1_core::Unmeasured::Format => cases::D2d1Case::UnmeasuredFormat,
            sake_d2d1_core::Unmeasured::Options => cases::D2d1Case::UnmeasuredOptions,
            sake_d2d1_core::Unmeasured::Interface => cases::D2d1Case::UnmeasuredInterface,
            sake_d2d1_core::Unmeasured::Text => cases::D2d1Case::UnmeasuredText,
        }
    }
}
