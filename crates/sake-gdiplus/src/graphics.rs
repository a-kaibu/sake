//! GDI+ の描く先 (GpGraphics) の 36 個の関数の表。
//!
//! 状態と規則は [`sake_gdiplus_rules::graphics`]、作る三つの関数の他の処理は [`sake_gdiplus_core::graphics::calls`] にある。
//! ここは表の行、実行の文脈から状態を借りる関数、DC・ウィンドウ・絵から描く先を作る関数 (`create`) を持つ。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::graphics::calls;

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::graphics::{Graphics, Settings, Target};

mod create;

use create::{create_from_dc, create_from_window, get_image_graphics_context};

/// 描く先の関数が借りる状態。
fn graphics<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (graphics, matrices, states) = gdiplus.objects.graphics_shelf();
    calls::State { running, graphics, matrices, states, guest: Guest::new(env, process) }
}

/// 描く先の関数。
pub static APIS: [Api; 36] = [
    api!(Gdiplus, "GdipGetWorldTransform", narrow pure(graphics) calls::get_world_transform),
    api!(Gdiplus, "GdipMultiplyWorldTransform", narrow pure(graphics) calls::multiply_world_transform),
    api!(Gdiplus, "GdipResetWorldTransform", narrow pure(graphics) calls::reset_world_transform),
    api!(Gdiplus, "GdipRotateWorldTransform", narrow pure(graphics) calls::rotate_world_transform),
    api!(Gdiplus, "GdipScaleWorldTransform", narrow pure(graphics) calls::scale_world_transform),
    api!(Gdiplus, "GdipSetWorldTransform", narrow pure(graphics) calls::set_world_transform),
    api!(Gdiplus, "GdipTranslateWorldTransform", narrow pure(graphics) calls::translate_world_transform),
    api!(Gdiplus, "GdipBeginContainer", narrow pure(graphics) calls::begin_rect_container),
    api!(Gdiplus, "GdipBeginContainer2", narrow pure(graphics) calls::begin_container),
    api!(Gdiplus, "GdipBeginContainerI", narrow pure(graphics) calls::begin_rect_container_i),
    api!(Gdiplus, "GdipEndContainer", narrow pure(graphics) calls::end_container),
    api!(Gdiplus, "GdipRestoreGraphics", narrow pure(graphics) calls::restore_graphics),
    api!(Gdiplus, "GdipSaveGraphics", narrow pure(graphics) calls::save_graphics),
    api!(Gdiplus, "GdipCreateFromHDC", create_from_dc),
    api!(Gdiplus, "GdipCreateFromHWND", create_from_window),
    api!(Gdiplus, "GdipDeleteGraphics", narrow pure(graphics) calls::delete_graphics),
    api!(Gdiplus, "GdipFlush", narrow pure(graphics) calls::flush),
    api!(Gdiplus, "GdipGetCompositingMode", narrow pure(graphics) calls::get_compositing_mode),
    api!(Gdiplus, "GdipGetCompositingQuality", narrow pure(graphics) calls::get_compositing_quality),
    api!(Gdiplus, "GdipGetImageGraphicsContext", get_image_graphics_context),
    api!(Gdiplus, "GdipGetInterpolationMode", narrow pure(graphics) calls::get_interpolation_mode),
    api!(Gdiplus, "GdipGetPageScale", narrow pure(graphics) calls::get_page_scale),
    api!(Gdiplus, "GdipGetPageUnit", narrow pure(graphics) calls::get_page_unit),
    api!(Gdiplus, "GdipGetRenderingOrigin", narrow pure(graphics) calls::get_rendering_origin),
    api!(Gdiplus, "GdipGetSmoothingMode", narrow pure(graphics) calls::get_smoothing_mode),
    api!(Gdiplus, "GdipGetTextContrast", narrow pure(graphics) calls::get_text_contrast),
    api!(Gdiplus, "GdipGetTextRenderingHint", narrow pure(graphics) calls::get_text_rendering_hint),
    api!(Gdiplus, "GdipSetCompositingMode", narrow pure(graphics) calls::set_compositing_mode),
    api!(Gdiplus, "GdipSetCompositingQuality", narrow pure(graphics) calls::set_compositing_quality),
    api!(Gdiplus, "GdipSetInterpolationMode", narrow pure(graphics) calls::set_interpolation_mode),
    api!(Gdiplus, "GdipSetPageScale", narrow pure(graphics) calls::set_page_scale),
    api!(Gdiplus, "GdipSetPageUnit", narrow pure(graphics) calls::set_page_unit),
    api!(Gdiplus, "GdipSetRenderingOrigin", narrow pure(graphics) calls::set_rendering_origin),
    api!(Gdiplus, "GdipSetSmoothingMode", narrow pure(graphics) calls::set_smoothing_mode),
    api!(Gdiplus, "GdipSetTextContrast", narrow pure(graphics) calls::set_text_contrast),
    api!(Gdiplus, "GdipSetTextRenderingHint", narrow pure(graphics) calls::set_text_rendering_hint),
];
