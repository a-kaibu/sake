//! Direct2D のインターフェイスの仮想関数の表。
//!
//! 並びは Windows SDK の d2d1.h・d2d1_1.h・d2d1_2.h の宣言の順で、guest/d2d.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

mod layer;
mod bbrush;
mod ibrush;
mod list;
mod context;
mod effect;
mod dc;
mod factory;
mod geometry;
mod interop;
mod radial;
mod targets;

use crate::d2d1::object::querying;
use sake_d2d1_core::unknown::{QueryInterface, query_renderer};
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use crate::d2d1::handing::handing;
use sake_d2d1_core::handing::{GetBlockParams, SetBlockParams};
use self::dc::ID2D1DCRENDERTARGET;
pub use self::factory::ID2D1FACTORY2;
pub use self::geometry::{ID2D1RECTANGLEGEOMETRY, ID2D1ROUNDEDRECTANGLEGEOMETRY, ID2D1ELLIPSEGEOMETRY, ID2D1GEOMETRYGROUP, ID2D1TRANSFORMEDGEOMETRY, ID2D1PATHGEOMETRY1, ID2D1GEOMETRYSINK, ID2D1STROKESTYLE1};
pub use self::layer::ID2D1LAYER;
pub use self::context::{ID2D1DEVICE, ID2D1DEVICECONTEXT};
pub use self::interop::ID2D1GDIINTEROPRENDERTARGET;
pub use self::radial::ID2D1RADIALGRADIENTBRUSH;
pub use self::bbrush::ID2D1BITMAPBRUSH;
pub use self::ibrush::ID2D1IMAGEBRUSH;
pub use self::list::ID2D1COMMANDLIST;
pub use self::effect::{ID2D1EFFECT, ID2D1IMAGE};

pub use self::targets::{
    ID2D1BITMAP, ID2D1BITMAPRENDERTARGET,
    ID2D1GRADIENTSTOPCOLLECTION, ID2D1HWNDRENDERTARGET, ID2D1LINEARGRADIENTBRUSH, ID2D1SOLIDCOLORBRUSH,
};
use sake_d2d1_core::glyphs::RendererGlyphRun;
use super::paints::painter;
use sake_d2d1_core::paints as paint_calls;
use super::figures::figures;
use sake_d2d1_core::figures::{get_description, get_description1, set_description1, set_description};
use sake::win::api::api;
use sake_d2d1_core::interfaces::{Class, Face};
use sake::win::ole32::com::{Interface, Slot};
use crate::d2d1::held::held;
use sake_d2d1_core::held as held_calls;

/// DrawText と DrawTextLayout がレイアウトに渡す描き手 (IDWritePixelSnapping の後に IDWriteTextRenderer の方法が並ぶ)。
pub static IDWRITETEXTRENDERER: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "IDWriteTextRenderer",
    slots: &[
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::QueryInterface", narrow pure(querying) query_renderer)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::IsPixelSnappingDisabled", narrow pure(held) held_calls::snapping_disabled)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::GetCurrentTransform", narrow pure(held) held_calls::current_transform)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::GetPixelsPerDip", narrow pure(held) held_calls::pixels_per_dip)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::DrawGlyphRun", narrow step(painter) RendererGlyphRun)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::DrawUnderline", narrow pure(painter) paint_calls::draw_underline)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::DrawStrikethrough", narrow pure(painter) paint_calls::draw_strikethrough)),
        Slot::Missing("IDWriteTextRenderer::DrawInlineObject"),
    ],
};

/// 工場の ID2D1Multithread。
pub static ID2D1MULTITHREAD: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1Multithread",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Multithread::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1Multithread::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Multithread::Release", step(droppings) Release)),
        Slot::Missing("ID2D1Multithread::GetMultithreadProtected"),
        Slot::Missing("ID2D1Multithread::Enter"),
        Slot::Missing("ID2D1Multithread::Leave"),
    ],
};

/// 描画の状態。
pub static ID2D1DRAWINGSTATEBLOCK1: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1DrawingStateBlock1",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::GetDescription", narrow pure(figures) get_description)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::SetDescription", narrow pure(figures) set_description)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::SetTextRenderingParams", narrow step(handing) SetBlockParams)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::GetTextRenderingParams", narrow step(handing) GetBlockParams)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::GetDescription1", narrow pure(figures) get_description1)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::SetDescription1", narrow pure(figures) set_description1)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 29] = [
    &IDWRITETEXTRENDERER,
    &ID2D1FACTORY2,
    &ID2D1MULTITHREAD,
    &ID2D1RECTANGLEGEOMETRY,
    &ID2D1ROUNDEDRECTANGLEGEOMETRY,
    &ID2D1ELLIPSEGEOMETRY,
    &ID2D1GEOMETRYGROUP,
    &ID2D1TRANSFORMEDGEOMETRY,
    &ID2D1PATHGEOMETRY1,
    &ID2D1GEOMETRYSINK,
    &ID2D1STROKESTYLE1,
    &ID2D1DRAWINGSTATEBLOCK1,
    &ID2D1DCRENDERTARGET,
    &targets::ID2D1HWNDRENDERTARGET,
    &targets::ID2D1BITMAPRENDERTARGET,
    &targets::ID2D1BITMAP,
    &targets::ID2D1SOLIDCOLORBRUSH,
    &targets::ID2D1LINEARGRADIENTBRUSH,
    &radial::ID2D1RADIALGRADIENTBRUSH,
    &bbrush::ID2D1BITMAPBRUSH,
    &ibrush::ID2D1IMAGEBRUSH,
    &list::ID2D1COMMANDLIST,
    &effect::ID2D1EFFECT,
    &effect::ID2D1IMAGE,
    &targets::ID2D1GRADIENTSTOPCOLLECTION,
    &context::ID2D1DEVICECONTEXT,
    &ID2D1GDIINTEROPRENDERTARGET,
    &context::ID2D1DEVICE,
    &layer::ID2D1LAYER,
];

/// 種類 `class` のポインタ `face` の仮想関数の表。
///
/// # 契約
/// - 後: 種類の表。工場と描画先の別のポインタは、その面の表 @test(sake::guests d2dfact::the_default_host_matches_windows)
pub(super) const fn interface(class: Class, face: Face) -> &'static Interface {
    match (face, class) {
        (Face::Multithread, _) => &ID2D1MULTITHREAD,
        (Face::Main, Class::Factory) => &ID2D1FACTORY2,
        (Face::Main, Class::Rectangle) => &ID2D1RECTANGLEGEOMETRY,
        (Face::Main, Class::Rounded) => &ID2D1ROUNDEDRECTANGLEGEOMETRY,
        (Face::Main, Class::Ellipse) => &ID2D1ELLIPSEGEOMETRY,
        (Face::Main, Class::Group) => &ID2D1GEOMETRYGROUP,
        (Face::Main, Class::Transformed) => &ID2D1TRANSFORMEDGEOMETRY,
        (Face::Main, Class::Path) => &ID2D1PATHGEOMETRY1,
        (Face::Main, Class::Sink) => &ID2D1GEOMETRYSINK,
        (Face::Main, Class::Stroke) => &ID2D1STROKESTYLE1,
        (Face::Context, _) | (Face::Main, Class::Context | Class::WicTarget) => &ID2D1DEVICECONTEXT,
        (Face::Interop, _) => &ID2D1GDIINTEROPRENDERTARGET,
        (Face::Output, _) => &effect::ID2D1IMAGE,
        (Face::Main, Class::Effect) => &ID2D1EFFECT,
        (Face::Main, Class::Block) => &ID2D1DRAWINGSTATEBLOCK1,
        (Face::Main, Class::Device) => &ID2D1DEVICE,
        (Face::Main, Class::WindowTarget) => &ID2D1HWNDRENDERTARGET,
        (Face::Main, Class::DcTarget) => &ID2D1DCRENDERTARGET,
        (Face::Main, Class::BitmapTarget) => &ID2D1BITMAPRENDERTARGET,
        (Face::Main, Class::Bitmap) => &ID2D1BITMAP,
        (Face::Main, Class::Solid) => &ID2D1SOLIDCOLORBRUSH,
        (Face::Main, Class::Linear) => &ID2D1LINEARGRADIENTBRUSH,
        (Face::Main, Class::Radial) => &ID2D1RADIALGRADIENTBRUSH,
        (Face::Main, Class::BitmapBrush) => &ID2D1BITMAPBRUSH,
        (Face::Main, Class::ImageBrush) => &ID2D1IMAGEBRUSH,
        (Face::Main, Class::Stops) => &ID2D1GRADIENTSTOPCOLLECTION,
        (Face::Main, Class::Renderer) => &IDWRITETEXTRENDERER,
        (Face::Main, Class::Layer) => &ID2D1LAYER,
        (Face::Main, Class::CommandList) => &ID2D1COMMANDLIST,
    }
}
