//! GDI+ の描く先 (GpGraphics) の 36 個の関数の表。
//!
//! 状態と規則は [`sake_gdiplus_rules::graphics`]、処理は [`sake_gdiplus_core::graphics::calls`] と、DC・ウィンドウ・絵から描く先を作る
//! [`sake_gdiplus_core::graphics::create`] にある。ここは表の行と、実行の文脈から状態を借りる関数を持つ。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::graphics::{calls, create};

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::graphics::Graphics;

/// 描く先を作る関数の借りる状態。
fn creating<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> create::State<'a> {
    let process = ctx.process();
    let (gdiplus, under, _, env) = ctx.layers();
    let (made, graphics, images) = gdiplus.objects.creation_shelf();
    create::State { running: gdiplus.running != 0, made, graphics, images, sheets: &gdiplus.sheets, dcs: &under.gdi, windows: &under.user, guest: Guest::new(env, process) }
}

/// 描く先の関数が借りる状態。
fn graphics<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let arithmetic = crate::arithmetic(ctx);
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (graphics, matrices, states) = gdiplus.objects.graphics_shelf();
    calls::State { running, graphics, matrices, states, arithmetic, guest: Guest::new(env, process) }
}

/// 描く先の関数。
pub static APIS: [Api; 43] = [
    api!(Gdiplus, "GdipGetWorldTransform", pure(graphics) calls::get_world_transform),
    api!(Gdiplus, "GdipMultiplyWorldTransform", pure(graphics) calls::multiply_world_transform),
    api!(Gdiplus, "GdipResetWorldTransform", pure(graphics) calls::reset_world_transform),
    api!(Gdiplus, "GdipRotateWorldTransform", narrow pure(graphics) calls::rotate_world_transform),
    api!(Gdiplus, "GdipScaleWorldTransform", pure(graphics) calls::scale_world_transform),
    api!(Gdiplus, "GdipSetWorldTransform", pure(graphics) calls::set_world_transform),
    api!(Gdiplus, "GdipTranslateWorldTransform", pure(graphics) calls::translate_world_transform),
    api!(Gdiplus, "GdipBeginContainer", narrow pure(graphics) calls::begin_rect_container),
    api!(Gdiplus, "GdipBeginContainer2", pure(graphics) calls::begin_container),
    api!(Gdiplus, "GdipBeginContainerI", narrow pure(graphics) calls::begin_rect_container_i),
    api!(Gdiplus, "GdipEndContainer", pure(graphics) calls::end_container),
    api!(Gdiplus, "GdipRestoreGraphics", pure(graphics) calls::restore_graphics),
    api!(Gdiplus, "GdipSaveGraphics", pure(graphics) calls::save_graphics),
    api!(Gdiplus, "GdipCreateFromHDC", pure(creating) create::create_from_dc),
    api!(Gdiplus, "GdipCreateFromHWND", pure(creating) create::create_from_window),
    api!(Gdiplus, "GdipDeleteGraphics", pure(graphics) calls::delete_graphics),
    api!(Gdiplus, "GdipFlush", pure(graphics) calls::flush),
    api!(Gdiplus, "GdipGetCompositingMode", pure(graphics) calls::get_compositing_mode),
    api!(Gdiplus, "GdipGetCompositingQuality", pure(graphics) calls::get_compositing_quality),
    api!(Gdiplus, "GdipGetImageGraphicsContext", narrow pure(creating) create::get_image_graphics_context),
    api!(Gdiplus, "GdipGetInterpolationMode", pure(graphics) calls::get_interpolation_mode),
    api!(Gdiplus, "GdipGetPageScale", pure(graphics) calls::get_page_scale),
    api!(Gdiplus, "GdipGetDpiX", pure(graphics) calls::get_dpi_x),
    api!(Gdiplus, "GdipGetDpiY", pure(graphics) calls::get_dpi_y),
    api!(Gdiplus, "GdipTransformPoints", pure(graphics) calls::transform_points),
    api!(Gdiplus, "GdipTransformPointsI", pure(graphics) calls::transform_points_i),
    api!(Gdiplus, "GdipGetPageUnit", pure(graphics) calls::get_page_unit),
    api!(Gdiplus, "GdipGetRenderingOrigin", pure(graphics) calls::get_rendering_origin),
    api!(Gdiplus, "GdipGetPixelOffsetMode", pure(graphics) calls::get_pixel_offset_mode),
    api!(Gdiplus, "GdipGetSmoothingMode", pure(graphics) calls::get_smoothing_mode),
    api!(Gdiplus, "GdipGetTextContrast", pure(graphics) calls::get_text_contrast),
    api!(Gdiplus, "GdipGetTextRenderingHint", pure(graphics) calls::get_text_rendering_hint),
    api!(Gdiplus, "GdipSetCompositingMode", pure(graphics) calls::set_compositing_mode),
    api!(Gdiplus, "GdipResetPageTransform", pure(graphics) calls::reset_page_transform),
    api!(Gdiplus, "GdipSetCompositingQuality", pure(graphics) calls::set_compositing_quality),
    api!(Gdiplus, "GdipSetInterpolationMode", pure(graphics) calls::set_interpolation_mode),
    api!(Gdiplus, "GdipSetPageScale", pure(graphics) calls::set_page_scale),
    api!(Gdiplus, "GdipSetPageUnit", pure(graphics) calls::set_page_unit),
    api!(Gdiplus, "GdipSetPixelOffsetMode", pure(graphics) calls::set_pixel_offset_mode),
    api!(Gdiplus, "GdipSetRenderingOrigin", pure(graphics) calls::set_rendering_origin),
    api!(Gdiplus, "GdipSetSmoothingMode", pure(graphics) calls::set_smoothing_mode),
    api!(Gdiplus, "GdipSetTextContrast", pure(graphics) calls::set_text_contrast),
    api!(Gdiplus, "GdipSetTextRenderingHint", pure(graphics) calls::set_text_rendering_hint),
];
