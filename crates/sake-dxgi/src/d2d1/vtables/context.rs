//! 装置と装置の文脈の仮想関数の表。

use sake_d2d1_core::surfaces::CreateSharedBitmap;
use crate::d2d1::surface::surfacing;
use sake_d2d1_core::surfaces::{CreateBitmapFromSurface, CreateOwnBitmap, SetTarget};
use crate::d2d1::window::hosted;
use sake_d2d1_core::hosted::CreateCompatibleRenderTarget;
use crate::d2d1::object::querying;
use sake_d2d1_core::unknown::QueryInterface;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use crate::d2d1::handing::handing;
use sake_d2d1_core::handing::{GetTextRenderingParams, RestoreDrawingState, SaveDrawingState, SetTextRenderingParams};
use crate::d2d1::settings::settings;
use sake_d2d1_core::settings as setting_calls;
use sake_d2d1_core::layouts::{DrawText, DrawTextLayout};
use sake_d2d1_core::glyphs::{DrawGlyphRun, DrawDescribedGlyphRun};
use sake_d2d1_core::wic::making::{CreateBitmapFromWicBitmap, CreateContextBitmapFromWicBitmap};
use crate::d2d1::frames::framing;
use sake_d2d1_core::frames::{BeginDraw, EndDraw, Flush};
use crate::d2d1::state::view::drawing;
use sake::win::api::api;
use sake_d2d1_core::drawing as drawings;
use sake::win::ole32::com::{Interface, Slot};
use crate::d2d1::held::held;
use sake_d2d1_core::held as held_calls;
use crate::d2d1::made::maker;
use sake_d2d1_core::made::{CreateBitmap, CreateSolidColorBrush, CreateLinearGradientBrush, CreateRadialGradientBrush, CreateBitmapBrush, CreateContextBitmapBrush, CreateImageBrush, CreateCommandList, CreateEffect, CreateLayer, CreateStopCollection, CreateContextStopCollection, CreateDeviceContext};
use crate::d2d1::paints::painter;
use sake_d2d1_core::bounds;
use sake_d2d1_core::paints as paint_calls;
use crate::d2d1::clips::clipping;
use sake_d2d1_core::canvases::clips as clip_calls;

/// 装置の文脈と、描画先の ID2D1DeviceContext。
pub static ID2D1DEVICECONTEXT: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1DeviceContext",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateBitmap", narrow step(maker) CreateBitmap)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateBitmapFromWicBitmap", narrow step(maker) CreateBitmapFromWicBitmap)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateSharedBitmap", narrow step(surfacing) CreateSharedBitmap)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateBitmapBrush", step(maker) CreateBitmapBrush)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateSolidColorBrush", step(maker) CreateSolidColorBrush)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateGradientStopCollection", step(maker) CreateStopCollection)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateLinearGradientBrush", step(maker) CreateLinearGradientBrush)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateRadialGradientBrush", step(maker) CreateRadialGradientBrush)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateCompatibleRenderTarget", narrow step(hosted) CreateCompatibleRenderTarget)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateLayer", step(maker) CreateLayer)),
        Slot::Missing("ID2D1DeviceContext::CreateMesh"),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawLine", narrow step(painter) paint_calls::DrawLine)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawRectangle", narrow step(painter) paint_calls::DrawRectangle)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::FillRectangle", narrow step(painter) paint_calls::FillRectangle)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawRoundedRectangle", narrow step(painter) paint_calls::DrawRoundedRectangle)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::FillRoundedRectangle", narrow step(painter) paint_calls::FillRoundedRectangle)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawEllipse", narrow step(painter) paint_calls::DrawEllipse)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::FillEllipse", narrow step(painter) paint_calls::FillEllipse)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawGeometry", narrow step(painter) paint_calls::DrawGeometry)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::FillGeometry", narrow step(painter) paint_calls::FillGeometry)),
        Slot::Missing("ID2D1DeviceContext::FillMesh"),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::FillOpacityMask", narrow step(painter) paint_calls::FillOpacityMask)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawBitmap", narrow step(painter) paint_calls::DrawBitmap)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawText", narrow step(painter) DrawText)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawTextLayout", narrow step(painter) DrawTextLayout)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawGlyphRun", narrow step(painter) DrawGlyphRun)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SetTransform", narrow pure(drawing) drawings::set_transform)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetTransform", narrow pure(drawing) drawings::get_transform)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SetAntialiasMode", narrow pure(drawing) drawings::set_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetAntialiasMode", narrow pure(drawing) drawings::get_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SetTextAntialiasMode", narrow pure(drawing) drawings::set_text_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetTextAntialiasMode", narrow pure(drawing) drawings::get_text_antialias_mode)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SetTextRenderingParams", narrow step(handing) SetTextRenderingParams)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetTextRenderingParams", narrow step(handing) GetTextRenderingParams)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SetTags", narrow pure(drawing) drawings::set_tags)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetTags", narrow pure(drawing) drawings::get_tags)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::PushLayer", narrow pure(painter) paint_calls::push_layer)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::PopLayer", narrow pure(painter) paint_calls::pop_layer)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::Flush", narrow step(framing) Flush)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SaveDrawingState", narrow step(handing) SaveDrawingState)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::RestoreDrawingState", narrow step(handing) RestoreDrawingState)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::PushAxisAlignedClip", narrow pure(clipping) clip_calls::push_axis_aligned_clip)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::PopAxisAlignedClip", narrow pure(clipping) clip_calls::pop_axis_aligned_clip)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::Clear", narrow pure(painter) paint_calls::clear)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::BeginDraw", narrow step(framing) BeginDraw)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::EndDraw", narrow step(framing) EndDraw)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetPixelFormat", narrow pure(drawing) drawings::get_pixel_format)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SetDpi", narrow pure(drawing) drawings::set_dpi)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetDpi", narrow pure(drawing) drawings::get_dpi)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetSize", narrow pure(drawing) drawings::get_size)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetPixelSize", narrow pure(drawing) drawings::get_pixel_size)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetMaximumBitmapSize", narrow pure(drawing) drawings::get_maximum_bitmap_size)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::IsSupported", narrow pure(drawing) drawings::is_supported)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateBitmap1", narrow step(surfacing) CreateOwnBitmap)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateBitmapFromWicBitmap", narrow step(maker) CreateContextBitmapFromWicBitmap)),
        Slot::Missing("ID2D1DeviceContext::CreateColorContext"),
        Slot::Missing("ID2D1DeviceContext::CreateColorContextFromFilename"),
        Slot::Missing("ID2D1DeviceContext::CreateColorContextFromWicColorContext"),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateBitmapFromDxgiSurface", narrow step(surfacing) CreateBitmapFromSurface)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateEffect", narrow step(maker) CreateEffect)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateGradientStopCollection", step(maker) CreateContextStopCollection)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateImageBrush", step(maker) CreateImageBrush)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateBitmapBrush", step(maker) CreateContextBitmapBrush)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::CreateCommandList", step(maker) CreateCommandList)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::IsDxgiFormatSupported", narrow pure(settings) setting_calls::is_dxgi_format_supported)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::IsBufferPrecisionSupported", narrow pure(settings) setting_calls::is_buffer_precision_supported)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetImageLocalBounds", narrow pure(painter) bounds::get_image_local_bounds)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetImageWorldBounds", narrow pure(painter) bounds::get_image_world_bounds)),
        Slot::Missing("ID2D1DeviceContext::GetGlyphRunWorldBounds"),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetDevice", narrow pure(settings) setting_calls::get_device)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SetTarget", narrow step(surfacing) SetTarget)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetTarget", narrow pure(settings) setting_calls::get_target)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SetRenderingControls", narrow pure(settings) setting_calls::set_rendering_controls)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetRenderingControls", narrow pure(settings) setting_calls::get_rendering_controls)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SetPrimitiveBlend", narrow pure(settings) setting_calls::set_primitive_blend)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetPrimitiveBlend", narrow pure(settings) setting_calls::get_primitive_blend)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::SetUnitMode", narrow pure(settings) setting_calls::set_unit_mode)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::GetUnitMode", narrow pure(settings) setting_calls::get_unit_mode)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawGlyphRun", narrow step(painter) DrawDescribedGlyphRun)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawImage", narrow step(painter) paint_calls::DrawImage)),
        Slot::Missing("ID2D1DeviceContext::DrawGdiMetafile"),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::DrawBitmap", narrow step(painter) paint_calls::DrawInterpolatedBitmap)),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::PushLayer", narrow pure(painter) paint_calls::push_layer)),
        Slot::Missing("ID2D1DeviceContext::InvalidateEffectInputRectangle"),
        Slot::Missing("ID2D1DeviceContext::GetEffectInvalidRectangleCount"),
        Slot::Missing("ID2D1DeviceContext::GetEffectInvalidRectangles"),
        Slot::Missing("ID2D1DeviceContext::GetEffectRequiredInputRectangles"),
        Slot::Api(api!(D2d1, "ID2D1DeviceContext::FillOpacityMask", narrow step(painter) paint_calls::FillContextOpacityMask)),
        Slot::Missing("ID2D1DeviceContext::CreateFilledGeometryRealization"),
        Slot::Missing("ID2D1DeviceContext::CreateStrokedGeometryRealization"),
        Slot::Missing("ID2D1DeviceContext::DrawGeometryRealization"),
        Slot::Missing("ID2D1DeviceContext::CreateInk"),
        Slot::Missing("ID2D1DeviceContext::CreateInkStyle"),
        Slot::Missing("ID2D1DeviceContext::CreateGradientMesh"),
        Slot::Missing("ID2D1DeviceContext::CreateImageSourceFromWic"),
        Slot::Missing("ID2D1DeviceContext::CreateLookupTable3D"),
        Slot::Missing("ID2D1DeviceContext::CreateImageSourceFromDxgi"),
        Slot::Missing("ID2D1DeviceContext::GetGradientMeshWorldBounds"),
        Slot::Missing("ID2D1DeviceContext::DrawInk"),
        Slot::Missing("ID2D1DeviceContext::DrawGradientMesh"),
        Slot::Missing("ID2D1DeviceContext::DrawGdiMetafile1"),
        Slot::Missing("ID2D1DeviceContext::CreateTransformedImageSource"),
        Slot::Missing("ID2D1DeviceContext::CreateSpriteBatch"),
        Slot::Missing("ID2D1DeviceContext::DrawSpriteBatch"),
        Slot::Missing("ID2D1DeviceContext::CreateSvgGlyphStyle"),
        Slot::Missing("ID2D1DeviceContext::DrawText1"),
        Slot::Missing("ID2D1DeviceContext::DrawTextLayout1"),
        Slot::Missing("ID2D1DeviceContext::DrawColorBitmapGlyphRun"),
        Slot::Missing("ID2D1DeviceContext::DrawSvgGlyphRun"),
        Slot::Missing("ID2D1DeviceContext::GetColorBitmapGlyphImage"),
        Slot::Missing("ID2D1DeviceContext::GetSvgGlyphImage"),
        Slot::Missing("ID2D1DeviceContext::CreateSvgDocument"),
        Slot::Missing("ID2D1DeviceContext::DrawSvgDocument"),
        Slot::Missing("ID2D1DeviceContext::CreateColorContextFromDxgiColorSpace"),
        Slot::Missing("ID2D1DeviceContext::CreateColorContextFromSimpleColorProfile"),
        Slot::Missing("ID2D1DeviceContext::BlendImage"),
        Slot::Missing("ID2D1DeviceContext::GetPaintFeatureLevel"),
        Slot::Missing("ID2D1DeviceContext::DrawPaintGlyphRun"),
        Slot::Missing("ID2D1DeviceContext::DrawGlyphRunWithColorSupport"),
    ],
};

/// 装置 (ID2D1Device の 9 個の方法の後に ID2D1Device1 の方法が並ぶ)。
pub static ID2D1DEVICE: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1Device",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Device::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1Device::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Device::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1Device::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1Device::CreateDeviceContext", step(maker) CreateDeviceContext)),
        Slot::Missing("ID2D1Device::CreatePrintControl"),
        Slot::Api(api!(D2d1, "ID2D1Device::SetMaximumTextureMemory", narrow pure(settings) setting_calls::set_maximum_texture_memory)),
        Slot::Api(api!(D2d1, "ID2D1Device::GetMaximumTextureMemory", narrow pure(settings) setting_calls::get_maximum_texture_memory)),
        Slot::Api(api!(D2d1, "ID2D1Device::ClearResources", narrow pure(settings) setting_calls::clear_resources)),
        Slot::Api(api!(D2d1, "ID2D1Device::GetRenderingPriority", narrow pure(settings) setting_calls::get_rendering_priority)),
        Slot::Api(api!(D2d1, "ID2D1Device::SetRenderingPriority", narrow pure(settings) setting_calls::set_rendering_priority)),
        Slot::Api(api!(D2d1, "ID2D1Device::CreateDeviceContext1", step(maker) CreateDeviceContext)),
        Slot::Api(api!(D2d1, "ID2D1Device::CreateDeviceContext2", step(maker) CreateDeviceContext)),
        Slot::Missing("ID2D1Device::FlushDeviceContexts"),
        Slot::Missing("ID2D1Device::GetDxgiDevice"),
        Slot::Api(api!(D2d1, "ID2D1Device::CreateDeviceContext3", step(maker) CreateDeviceContext)),
        Slot::Api(api!(D2d1, "ID2D1Device::CreateDeviceContext4", step(maker) CreateDeviceContext)),
        Slot::Api(api!(D2d1, "ID2D1Device::SetMaximumColorGlyphCacheMemory", narrow pure(settings) setting_calls::set_glyph_memory)),
        Slot::Api(api!(D2d1, "ID2D1Device::GetMaximumColorGlyphCacheMemory", narrow pure(settings) setting_calls::get_glyph_memory)),
        Slot::Api(api!(D2d1, "ID2D1Device::CreateDeviceContext5", step(maker) CreateDeviceContext)),
        Slot::Api(api!(D2d1, "ID2D1Device::CreateDeviceContext6", step(maker) CreateDeviceContext)),
        Slot::Api(api!(D2d1, "ID2D1Device::CreateDeviceContext7", step(maker) CreateDeviceContext)),
    ],
};
