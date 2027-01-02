//! 描画先と、描画先の作る物 (ビットマップ・ブラシ・色の並び) と装置の表。並びの約束は [`super`] と同じ。

use sake_d2d1_core::surfaces::CreateSharedBitmap;
use crate::d2d1::surface::surfacing;
use sake_d2d1_core::surfaces::{GetSurface};
use crate::d2d1::window::hosted;
use sake_d2d1_core::hosted::{CheckWindowState, Resize, CreateCompatibleRenderTarget};
use crate::d2d1::object::querying;
use sake_d2d1_core::unknown::QueryInterface;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use crate::d2d1::handing::handing;
use sake_d2d1_core::handing::{GetTextRenderingParams, RestoreDrawingState, SaveDrawingState, SetTextRenderingParams};
use sake_d2d1_core::layouts::{DrawText, DrawTextLayout};
use sake_d2d1_core::glyphs::DrawGlyphRun;
use sake_d2d1_core::wic::making::{CreateBitmapFromWicBitmap};
use crate::d2d1::frames::snapshot;
use sake_d2d1_core::frames::CopyFromRenderTarget;
use crate::d2d1::bitmap::view::bitmaps;
use sake_d2d1_core::bitmaps as bitmap_calls;
use sake_d2d1_core::stops as calls;
use crate::d2d1::brush::stops::{listed_stops, stop_collections};
use crate::d2d1::frames::framing;
use sake_d2d1_core::frames::{BeginDraw, EndDraw, Flush};
use crate::d2d1::state::view::drawing;
use crate::d2d1::brush::view::values;
use sake::win::api::api;
use sake_d2d1_core::values as brush_values;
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

/// ウィンドウの描画先。
pub static ID2D1HWNDRENDERTARGET: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1HwndRenderTarget",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CreateBitmap", narrow step(maker) CreateBitmap)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CreateBitmapFromWicBitmap", narrow step(maker) CreateBitmapFromWicBitmap)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CreateSharedBitmap", narrow step(surfacing) CreateSharedBitmap)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CreateBitmapBrush", step(maker) CreateBitmapBrush)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CreateSolidColorBrush", step(maker) CreateSolidColorBrush)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CreateGradientStopCollection", step(maker) CreateStopCollection)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CreateLinearGradientBrush", step(maker) CreateLinearGradientBrush)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CreateRadialGradientBrush", step(maker) CreateRadialGradientBrush)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CreateCompatibleRenderTarget", narrow step(hosted) CreateCompatibleRenderTarget)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CreateLayer", step(maker) CreateLayer)),
        Slot::Missing("ID2D1HwndRenderTarget::CreateMesh"),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::DrawLine", narrow pure(painter) paint_calls::draw_line)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::DrawRectangle", narrow pure(painter) paint_calls::draw_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::FillRectangle", narrow pure(painter) paint_calls::fill_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::DrawRoundedRectangle", narrow pure(painter) paint_calls::draw_rounded_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::FillRoundedRectangle", narrow pure(painter) paint_calls::fill_rounded_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::DrawEllipse", narrow pure(painter) paint_calls::draw_ellipse)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::FillEllipse", narrow pure(painter) paint_calls::fill_ellipse)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::DrawGeometry", narrow pure(painter) paint_calls::draw_geometry)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::FillGeometry", narrow pure(painter) paint_calls::fill_geometry)),
        Slot::Missing("ID2D1HwndRenderTarget::FillMesh"),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::FillOpacityMask", narrow pure(painter) paint_calls::fill_opacity_mask)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::DrawBitmap", narrow pure(painter) paint_calls::draw_bitmap)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::DrawText", narrow step(painter) DrawText)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::DrawTextLayout", narrow step(painter) DrawTextLayout)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::DrawGlyphRun", narrow step(painter) DrawGlyphRun)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::SetTransform", narrow pure(drawing) drawings::set_transform)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetTransform", narrow pure(drawing) drawings::get_transform)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::SetAntialiasMode", narrow pure(drawing) drawings::set_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetAntialiasMode", narrow pure(drawing) drawings::get_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::SetTextAntialiasMode", narrow pure(drawing) drawings::set_text_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetTextAntialiasMode", narrow pure(drawing) drawings::get_text_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::SetTextRenderingParams", narrow step(handing) SetTextRenderingParams)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetTextRenderingParams", narrow step(handing) GetTextRenderingParams)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::SetTags", narrow pure(drawing) drawings::set_tags)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetTags", narrow pure(drawing) drawings::get_tags)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::PushLayer", narrow pure(painter) paint_calls::push_layer)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::PopLayer", narrow pure(painter) paint_calls::pop_layer)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::Flush", narrow step(framing) Flush)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::SaveDrawingState", narrow step(handing) SaveDrawingState)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::RestoreDrawingState", narrow step(handing) RestoreDrawingState)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::PushAxisAlignedClip", narrow pure(clipping) clip_calls::push_axis_aligned_clip)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::PopAxisAlignedClip", narrow pure(clipping) clip_calls::pop_axis_aligned_clip)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::Clear", narrow pure(painter) paint_calls::clear)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::BeginDraw", narrow step(framing) BeginDraw)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::EndDraw", narrow step(framing) EndDraw)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetPixelFormat", narrow pure(drawing) drawings::get_pixel_format)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::SetDpi", narrow pure(drawing) drawings::set_dpi)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetDpi", narrow pure(drawing) drawings::get_dpi)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetSize", narrow pure(drawing) drawings::get_size)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetPixelSize", narrow pure(drawing) drawings::get_pixel_size)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetMaximumBitmapSize", narrow pure(drawing) drawings::get_maximum_bitmap_size)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::IsSupported", narrow pure(drawing) drawings::is_supported)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::CheckWindowState", narrow step(hosted) CheckWindowState)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::Resize", narrow step(hosted) Resize)),
        Slot::Api(api!(D2d1, "ID2D1HwndRenderTarget::GetHwnd", narrow pure(held) held_calls::get_hwnd)),
    ],
};

/// 合わせた描画先。
pub static ID2D1BITMAPRENDERTARGET: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1BitmapRenderTarget",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::CreateBitmap", narrow step(maker) CreateBitmap)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::CreateBitmapFromWicBitmap", narrow step(maker) CreateBitmapFromWicBitmap)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::CreateSharedBitmap", narrow step(surfacing) CreateSharedBitmap)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::CreateBitmapBrush", step(maker) CreateBitmapBrush)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::CreateSolidColorBrush", step(maker) CreateSolidColorBrush)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::CreateGradientStopCollection", step(maker) CreateStopCollection)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::CreateLinearGradientBrush", step(maker) CreateLinearGradientBrush)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::CreateRadialGradientBrush", step(maker) CreateRadialGradientBrush)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::CreateCompatibleRenderTarget", narrow step(hosted) CreateCompatibleRenderTarget)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::CreateLayer", step(maker) CreateLayer)),
        Slot::Missing("ID2D1BitmapRenderTarget::CreateMesh"),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::DrawLine", narrow pure(painter) paint_calls::draw_line)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::DrawRectangle", narrow pure(painter) paint_calls::draw_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::FillRectangle", narrow pure(painter) paint_calls::fill_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::DrawRoundedRectangle", narrow pure(painter) paint_calls::draw_rounded_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::FillRoundedRectangle", narrow pure(painter) paint_calls::fill_rounded_rectangle)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::DrawEllipse", narrow pure(painter) paint_calls::draw_ellipse)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::FillEllipse", narrow pure(painter) paint_calls::fill_ellipse)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::DrawGeometry", narrow pure(painter) paint_calls::draw_geometry)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::FillGeometry", narrow pure(painter) paint_calls::fill_geometry)),
        Slot::Missing("ID2D1BitmapRenderTarget::FillMesh"),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::FillOpacityMask", narrow pure(painter) paint_calls::fill_opacity_mask)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::DrawBitmap", narrow pure(painter) paint_calls::draw_bitmap)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::DrawText", narrow step(painter) DrawText)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::DrawTextLayout", narrow step(painter) DrawTextLayout)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::DrawGlyphRun", narrow step(painter) DrawGlyphRun)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::SetTransform", narrow pure(drawing) drawings::set_transform)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetTransform", narrow pure(drawing) drawings::get_transform)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::SetAntialiasMode", narrow pure(drawing) drawings::set_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetAntialiasMode", narrow pure(drawing) drawings::get_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::SetTextAntialiasMode", narrow pure(drawing) drawings::set_text_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetTextAntialiasMode", narrow pure(drawing) drawings::get_text_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::SetTextRenderingParams", narrow step(handing) SetTextRenderingParams)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetTextRenderingParams", narrow step(handing) GetTextRenderingParams)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::SetTags", narrow pure(drawing) drawings::set_tags)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetTags", narrow pure(drawing) drawings::get_tags)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::PushLayer", narrow pure(painter) paint_calls::push_layer)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::PopLayer", narrow pure(painter) paint_calls::pop_layer)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::Flush", narrow step(framing) Flush)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::SaveDrawingState", narrow step(handing) SaveDrawingState)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::RestoreDrawingState", narrow step(handing) RestoreDrawingState)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::PushAxisAlignedClip", narrow pure(clipping) clip_calls::push_axis_aligned_clip)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::PopAxisAlignedClip", narrow pure(clipping) clip_calls::pop_axis_aligned_clip)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::Clear", narrow pure(painter) paint_calls::clear)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::BeginDraw", narrow step(framing) BeginDraw)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::EndDraw", narrow step(framing) EndDraw)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetPixelFormat", narrow pure(drawing) drawings::get_pixel_format)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::SetDpi", narrow pure(drawing) drawings::set_dpi)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetDpi", narrow pure(drawing) drawings::get_dpi)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetSize", narrow pure(drawing) drawings::get_size)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetPixelSize", narrow pure(drawing) drawings::get_pixel_size)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetMaximumBitmapSize", narrow pure(drawing) drawings::get_maximum_bitmap_size)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::IsSupported", narrow pure(drawing) drawings::is_supported)),
        Slot::Api(api!(D2d1, "ID2D1BitmapRenderTarget::GetBitmap", narrow pure(held) held_calls::get_target_bitmap)),
    ],
};

/// ビットマップ (ID2D1Bitmap の 11 個の方法の後に ID2D1Bitmap1 の方法が並ぶ)。
pub static ID2D1BITMAP: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1Bitmap",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Bitmap::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::GetSize", narrow pure(bitmaps) bitmap_calls::get_size)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::GetPixelSize", narrow pure(bitmaps) bitmap_calls::get_pixel_size)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::GetPixelFormat", narrow pure(bitmaps) bitmap_calls::get_pixel_format)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::GetDpi", narrow pure(bitmaps) bitmap_calls::get_dpi)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::CopyFromBitmap", narrow step(bitmaps) bitmap_calls::copying::CopyFromBitmap)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::CopyFromRenderTarget", narrow step(snapshot) CopyFromRenderTarget)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::CopyFromMemory", narrow step(bitmaps) bitmap_calls::copying::CopyFromMemory)),
        Slot::Missing("ID2D1Bitmap::GetColorContext"),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::GetOptions", narrow pure(held) held_calls::get_options)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::GetSurface", narrow step(surfacing) GetSurface)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::Map", narrow step(bitmaps) bitmap_calls::mapping::Map)),
        Slot::Api(api!(D2d1, "ID2D1Bitmap::Unmap", narrow step(bitmaps) bitmap_calls::mapping::Unmap)),
    ],
};

/// 単色のブラシ。
pub static ID2D1SOLIDCOLORBRUSH: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1SolidColorBrush",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1SolidColorBrush::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1SolidColorBrush::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1SolidColorBrush::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1SolidColorBrush::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1SolidColorBrush::SetOpacity", narrow pure(values) brush_values::set_opacity)),
        Slot::Api(api!(D2d1, "ID2D1SolidColorBrush::SetTransform", narrow pure(values) brush_values::set_transform)),
        Slot::Api(api!(D2d1, "ID2D1SolidColorBrush::GetOpacity", narrow pure(values) brush_values::get_opacity)),
        Slot::Api(api!(D2d1, "ID2D1SolidColorBrush::GetTransform", narrow pure(values) brush_values::get_transform)),
        Slot::Api(api!(D2d1, "ID2D1SolidColorBrush::SetColor", narrow pure(values) brush_values::set_color)),
        Slot::Api(api!(D2d1, "ID2D1SolidColorBrush::GetColor", narrow pure(values) brush_values::get_color)),
    ],
};

/// 線形グラデーションのブラシ。
pub static ID2D1LINEARGRADIENTBRUSH: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1LinearGradientBrush",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::SetOpacity", narrow pure(values) brush_values::set_opacity)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::SetTransform", narrow pure(values) brush_values::set_transform)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::GetOpacity", narrow pure(values) brush_values::get_opacity)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::GetTransform", narrow pure(values) brush_values::get_transform)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::SetStartPoint", narrow pure(values) brush_values::set_start_point)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::SetEndPoint", narrow pure(values) brush_values::set_end_point)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::GetStartPoint", narrow pure(values) brush_values::get_start_point)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::GetEndPoint", narrow pure(values) brush_values::get_end_point)),
        Slot::Api(api!(D2d1, "ID2D1LinearGradientBrush::GetGradientStopCollection", narrow pure(values) brush_values::get_linear_stop_collection)),
    ],
};

/// 色の並び。
pub static ID2D1GRADIENTSTOPCOLLECTION: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1GradientStopCollection",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection::GetGradientStopCount", narrow pure(listed_stops) calls::get_gradient_stop_count)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection::GetGradientStops", narrow pure(listed_stops) calls::get_gradient_stops)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection::GetColorInterpolationGamma", pure(stop_collections) calls::get_color_interpolation_gamma)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection::GetExtendMode", narrow pure(listed_stops) calls::get_extend_mode)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection1::GetGradientStops1", narrow pure(listed_stops) calls::get_gradient_stops1)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection1::GetPreInterpolationSpace", pure(stop_collections) calls::get_pre_interpolation_space)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection1::GetPostInterpolationSpace", pure(stop_collections) calls::get_post_interpolation_space)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection1::GetBufferPrecision", pure(stop_collections) calls::get_buffer_precision)),
        Slot::Api(api!(D2d1, "ID2D1GradientStopCollection1::GetColorInterpolationMode", pure(stop_collections) calls::get_color_interpolation_mode)),
    ],
};
