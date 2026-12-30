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
use sake_vector::{blend, color, figure, form, image, matrix, paint, path, picture, queue, ramp, scene, stroke};
mod bitmap;
mod brush;
pub mod cases {
    //! d2d1 の、扱わない使い方 ([`sake_d2d1_core::cases`])。
    pub use sake_d2d1_core::cases::D2d1Case;
}
mod clips;
mod context;
mod dc;
mod device;
mod draw;
mod factory;
mod figures;
pub(crate) mod needs;
mod object;
#[cfg(kani)]
mod proofs;
mod settings;
mod held;
mod handing;
mod paints;
mod sink;
mod state;
mod straight;
mod surface;
mod target;
mod present;
pub mod vtables;
mod window;
mod layer;
mod made;
mod layout;
mod text;
mod wic;
mod wictarget;

use crate::dxgi::Dxgi;
use sake::win::ole32::shared::SharedObjects;
use sake_d2d1_core::interfaces::Face;
use self::object::Object;

/// d2d1.dll の状態。
#[derive(Debug, Default, Save)]
pub struct D2d1 {
    /// 生きているオブジェクト。
    objects: SharedObjects<Face, Object>,
    /// D2D1CreateFactory が一度でも失敗したか (最初の失敗の後だけ最後のエラーが違う)。
    refused: bool,
}

impl sake::win::ctx::SetsLastError for D2d1 {}

/// ゲストの方法を呼んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// WIC の源の方法。
    Wic(wic::Step),
    /// 文字の並びの書体の方法。
    Text(text::Step),
    /// DrawText と DrawTextLayout の呼ぶ方法。
    Layout(layout::Step),
    /// 描画先の WIC のビットマップの方法。
    Target(wictarget::Step),
}

impl sake::win::leaf::Continues for D2d1 {
    fn returned(ctx: &mut Ctx<'_, '_, D2d1>, next: Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        match next {
            Next::Wic(step) => wic::returned(ctx, step, result, contents),
            Next::Text(step) => text::returned(ctx, step, result, contents),
            Next::Layout(step) => layout::returned(ctx, step, result, contents),
            Next::Target(step) => wictarget::returned(ctx, step, result, contents),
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


