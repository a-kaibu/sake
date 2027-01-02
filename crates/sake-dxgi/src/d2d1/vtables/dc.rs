//! DC の描画先の仮想関数の表。並びの約束は [`super::super`] と同じ。

use crate::d2d1::surface::surfacing;
use sake_d2d1_core::surfaces::CreateSharedBitmap;
use crate::d2d1::window::hosted;
use sake_d2d1_core::hosted::{BindDc, CreateCompatibleRenderTarget};
use crate::d2d1::object::querying;
use sake_d2d1_core::unknown::QueryInterface;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use crate::d2d1::handing::handing;
use sake_d2d1_core::handing::{GetTextRenderingParams, RestoreDrawingState, SaveDrawingState, SetTextRenderingParams};
use sake_d2d1_core::layouts::{DrawText, DrawTextLayout};
use crate::d2d1::frames::framing;
use sake_d2d1_core::frames::{BeginDraw, EndDraw, Flush};
use sake_d2d1_core::glyphs::DrawGlyphRun;
use sake_d2d1_core::wic::making::{CreateBitmapFromWicBitmap};
use crate::d2d1::state::view::drawing;
use sake::win::api::api;
use sake_d2d1_core::drawing as drawings;
use sake::win::ole32::com::{Interface, Slot};
use crate::d2d1::held::held;
use sake_d2d1_core::held as held_calls;
use crate::d2d1::made::maker;
use sake_d2d1_core::made::{CreateBitmap, CreateSolidColorBrush, CreateLinearGradientBrush, CreateRadialGradientBrush, CreateBitmapBrush, CreateLayer, CreateStopCollection};
use crate::d2d1::paints::painter;
use sake_d2d1_core::paints as paint_calls;
use crate::d2d1::clips::clipping;
use sake_d2d1_core::canvases::clips as clip_calls;

/// DC の描画先。
pub static ID2D1DCRENDERTARGET: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1DCRenderTarget",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateBitmap", narrow step(maker) CreateBitmap)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateBitmapFromWicBitmap", narrow step(maker) CreateBitmapFromWicBitmap)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateSharedBitmap", narrow step(surfacing) CreateSharedBitmap)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateBitmapBrush", step(maker) CreateBitmapBrush)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateSolidColorBrush", step(maker) CreateSolidColorBrush)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateGradientStopCollection", step(maker) CreateStopCollection)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateLinearGradientBrush", step(maker) CreateLinearGradientBrush)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateRadialGradientBrush", step(maker) CreateRadialGradientBrush)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateCompatibleRenderTarget", narrow step(hosted) CreateCompatibleRenderTarget)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateLayer", step(maker) CreateLayer)),
        Slot::Missing("ID2D1DCRenderTarget::CreateMesh"),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawLine", narrow pure(painter) paint_calls::draw_line)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawRectangle", narrow pure(painter) paint_calls::draw_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::FillRectangle", narrow pure(painter) paint_calls::fill_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawRoundedRectangle", narrow pure(painter) paint_calls::draw_rounded_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::FillRoundedRectangle", narrow pure(painter) paint_calls::fill_rounded_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawEllipse", narrow pure(painter) paint_calls::draw_ellipse)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::FillEllipse", narrow pure(painter) paint_calls::fill_ellipse)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawGeometry", narrow pure(painter) paint_calls::draw_geometry)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::FillGeometry", narrow pure(painter) paint_calls::fill_geometry)),
        Slot::Missing("ID2D1DCRenderTarget::FillMesh"),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::FillOpacityMask", narrow pure(painter) paint_calls::fill_opacity_mask)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawBitmap", narrow pure(painter) paint_calls::draw_bitmap)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawText", narrow step(painter) DrawText)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawTextLayout", narrow step(painter) DrawTextLayout)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawGlyphRun", narrow step(painter) DrawGlyphRun)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetTransform", narrow pure(drawing) drawings::set_transform)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetTransform", narrow pure(drawing) drawings::get_transform)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetAntialiasMode", narrow pure(drawing) drawings::set_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetAntialiasMode", narrow pure(drawing) drawings::get_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetTextAntialiasMode", narrow pure(drawing) drawings::set_text_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetTextAntialiasMode", narrow pure(drawing) drawings::get_text_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetTextRenderingParams", narrow step(handing) SetTextRenderingParams)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetTextRenderingParams", narrow step(handing) GetTextRenderingParams)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetTags", narrow pure(drawing) drawings::set_tags)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetTags", narrow pure(drawing) drawings::get_tags)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::PushLayer", narrow pure(painter) paint_calls::push_layer)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::PopLayer", narrow pure(painter) paint_calls::pop_layer)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::Flush", narrow step(framing) Flush)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SaveDrawingState", narrow step(handing) SaveDrawingState)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::RestoreDrawingState", narrow step(handing) RestoreDrawingState)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::PushAxisAlignedClip", narrow pure(clipping) clip_calls::push_axis_aligned_clip)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::PopAxisAlignedClip", narrow pure(clipping) clip_calls::pop_axis_aligned_clip)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::Clear", narrow pure(painter) paint_calls::clear)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::BeginDraw", narrow step(framing) BeginDraw)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::EndDraw", narrow step(framing) EndDraw)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetPixelFormat", narrow pure(drawing) drawings::get_pixel_format)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetDpi", narrow pure(drawing) drawings::set_dpi)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetDpi", narrow pure(drawing) drawings::get_dpi)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetSize", narrow pure(drawing) drawings::get_size)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetPixelSize", narrow pure(drawing) drawings::get_pixel_size)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetMaximumBitmapSize", narrow pure(drawing) drawings::get_maximum_bitmap_size)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::IsSupported", narrow pure(drawing) drawings::is_supported)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::BindDC", narrow step(hosted) BindDc)),
    ],
};
