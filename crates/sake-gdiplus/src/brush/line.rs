//! GDI+ の線のグラデーションの筆 (GpLineGradient) の 29 個の関数。
//!
//! 作る計算は [`rules`] に、他の種類の筆と共通の部分は `kind`・`blend`・`turning` にある。どの関数も最後のエラーを変えない (guest/gdipline.golden)。

use sake::win::api::{Api, api};
use sake_gdiplus_core::brush::calls;

use crate::brush::view;


/// 線のグラデーションの筆の関数。
pub static APIS: [Api; 29] = [
    api!(Gdiplus, "GdipCreateLineBrush", narrow pure(view) calls::line::create_line_brush),
    api!(Gdiplus, "GdipCreateLineBrushFromRect", narrow pure(view) calls::line::create_line_brush_from_rect),
    api!(Gdiplus, "GdipCreateLineBrushFromRectI", narrow pure(view) calls::line::create_line_brush_from_rect_i),
    api!(Gdiplus, "GdipCreateLineBrushFromRectWithAngle", narrow pure(view) calls::line::create_line_brush_from_rect_with_angle),
    api!(Gdiplus, "GdipCreateLineBrushFromRectWithAngleI", narrow pure(view) calls::line::create_line_brush_from_rect_with_angle_i),
    api!(Gdiplus, "GdipCreateLineBrushI", narrow pure(view) calls::line::create_line_brush_i),
    api!(Gdiplus, "GdipGetLineBlend", narrow pure(view) calls::line::get_line_blend),
    api!(Gdiplus, "GdipGetLineBlendCount", narrow pure(view) calls::line::get_line_blend_count),
    api!(Gdiplus, "GdipGetLineColors", narrow pure(view) calls::line::get_line_colors),
    api!(Gdiplus, "GdipGetLineGammaCorrection", narrow pure(view) calls::line::get_line_gamma_correction),
    api!(Gdiplus, "GdipGetLinePresetBlend", narrow pure(view) calls::line::get_line_preset_blend),
    api!(Gdiplus, "GdipGetLinePresetBlendCount", narrow pure(view) calls::line::get_line_preset_blend_count),
    api!(Gdiplus, "GdipGetLineRect", narrow pure(view) calls::line::get_line_rect),
    api!(Gdiplus, "GdipGetLineRectI", narrow pure(view) calls::line::get_line_rect_i),
    api!(Gdiplus, "GdipGetLineTransform", narrow pure(view) calls::line::get_line_transform),
    api!(Gdiplus, "GdipGetLineWrapMode", narrow pure(view) calls::line::get_line_wrap_mode),
    api!(Gdiplus, "GdipMultiplyLineTransform", narrow pure(view) calls::line_set::multiply_line_transform),
    api!(Gdiplus, "GdipResetLineTransform", narrow pure(view) calls::line_set::reset_line_transform),
    api!(Gdiplus, "GdipRotateLineTransform", narrow pure(view) calls::line_set::rotate_line_transform),
    api!(Gdiplus, "GdipScaleLineTransform", narrow pure(view) calls::line_set::scale_line_transform),
    api!(Gdiplus, "GdipSetLineBlend", narrow pure(view) calls::line_set::set_line_blend),
    api!(Gdiplus, "GdipSetLineColors", narrow pure(view) calls::line_set::set_line_colors),
    api!(Gdiplus, "GdipSetLineGammaCorrection", narrow pure(view) calls::line_set::set_line_gamma_correction),
    api!(Gdiplus, "GdipSetLineLinearBlend", narrow pure(view) calls::line_set::set_line_linear_blend),
    api!(Gdiplus, "GdipSetLinePresetBlend", narrow pure(view) calls::line_set::set_line_preset_blend),
    api!(Gdiplus, "GdipSetLineSigmaBlend", narrow pure(view) calls::line_set::set_line_sigma_blend),
    api!(Gdiplus, "GdipSetLineTransform", narrow pure(view) calls::line_set::set_line_transform),
    api!(Gdiplus, "GdipSetLineWrapMode", narrow pure(view) calls::line_set::set_line_wrap_mode),
    api!(Gdiplus, "GdipTranslateLineTransform", narrow pure(view) calls::line_set::translate_line_transform),
];
