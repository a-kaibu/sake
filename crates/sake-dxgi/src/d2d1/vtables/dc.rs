//! DC の描画先の仮想関数の表。並びの約束は [`super::super`] と同じ。

use crate::d2d1::brush::bitmap::create_bitmap_brush;
use crate::d2d1::brush::radial::create_radial_gradient_brush;
use crate::d2d1::bitmap::create_bitmap;
use crate::d2d1::brush::{create_gradient_stop_collection, create_linear_gradient_brush, create_solid_color_brush};
use crate::d2d1::dc::bind_dc;
use crate::d2d1::draw::{clear, draw_bitmap, fill_ellipse, fill_geometry, fill_rectangle, fill_rounded_rectangle, pop_axis_aligned_clip, push_axis_aligned_clip};
use crate::d2d1::drawn::{draw_ellipse, draw_geometry, draw_line, draw_rectangle, draw_rounded_rectangle};
use crate::d2d1::factory::get_factory;
use crate::d2d1::layer::{create_layer, pop_layer, push_layer};
use crate::d2d1::layout::{draw_text, draw_text_layout};
use crate::d2d1::object::{add_ref, query_interface, release};
use crate::d2d1::state::{get_antialias_mode, get_dpi as state_get_dpi, get_maximum_bitmap_size, get_pixel_format as state_get_pixel_format, get_pixel_size as state_get_pixel_size, get_size as state_get_size, get_tags, get_text_antialias_mode, get_text_rendering_params as state_get_text_rendering_params, set_text_rendering_params, get_transform as state_get_transform, is_supported, restore_drawing_state, save_drawing_state, set_antialias_mode, set_dpi, set_tags, set_text_antialias_mode, set_transform as state_set_transform};
use crate::d2d1::target::{begin_draw, create_compatible_render_target, end_draw, flush};
use crate::d2d1::text::draw_glyph_run;
use crate::d2d1::wic::create_from_wic;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// DC の描画先。
pub static ID2D1DCRENDERTARGET: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1DCRenderTarget",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::QueryInterface", portable query_interface)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::AddRef", portable add_ref)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::Release", portable release)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetFactory", get_factory)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateBitmap", create_bitmap)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateBitmapFromWicBitmap", create_from_wic)),
        Slot::Missing("ID2D1DCRenderTarget::CreateSharedBitmap"),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateBitmapBrush", create_bitmap_brush)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateSolidColorBrush", create_solid_color_brush)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateGradientStopCollection", create_gradient_stop_collection)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateLinearGradientBrush", create_linear_gradient_brush)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateRadialGradientBrush", create_radial_gradient_brush)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateCompatibleRenderTarget", create_compatible_render_target)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::CreateLayer", create_layer)),
        Slot::Missing("ID2D1DCRenderTarget::CreateMesh"),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawLine", draw_line)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawRectangle", draw_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::FillRectangle", fill_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawRoundedRectangle", draw_rounded_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::FillRoundedRectangle", fill_rounded_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawEllipse", draw_ellipse)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::FillEllipse", fill_ellipse)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawGeometry", draw_geometry)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::FillGeometry", fill_geometry)),
        Slot::Missing("ID2D1DCRenderTarget::FillMesh"),
        Slot::Missing("ID2D1DCRenderTarget::FillOpacityMask"),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawBitmap", draw_bitmap)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawText", draw_text)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawTextLayout", draw_text_layout)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::DrawGlyphRun", draw_glyph_run)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetTransform", state_set_transform)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetTransform", state_get_transform)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetAntialiasMode", set_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetAntialiasMode", get_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetTextAntialiasMode", set_text_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetTextAntialiasMode", get_text_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetTextRenderingParams", set_text_rendering_params)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetTextRenderingParams", state_get_text_rendering_params)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetTags", set_tags)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetTags", get_tags)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::PushLayer", push_layer)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::PopLayer", pop_layer)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::Flush", flush)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SaveDrawingState", save_drawing_state)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::RestoreDrawingState", restore_drawing_state)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::PushAxisAlignedClip", push_axis_aligned_clip)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::PopAxisAlignedClip", pop_axis_aligned_clip)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::Clear", clear)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::BeginDraw", begin_draw)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::EndDraw", end_draw)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetPixelFormat", state_get_pixel_format)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::SetDpi", set_dpi)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetDpi", state_get_dpi)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetSize", state_get_size)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetPixelSize", state_get_pixel_size)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::GetMaximumBitmapSize", get_maximum_bitmap_size)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::IsSupported", is_supported)),
        Slot::Api(api!(D2d1, "ID2D1DCRenderTarget::BindDC", bind_dc)),
    ],
};
