//! GDI+ の道のグラデーションの筆 (GpPathGradient) の 37 個の関数。
//!
//! 作る計算は [`rules`] に、他の種類の筆と共通の部分は `kind`・`blend`・`turning` にある。どの関数も最後のエラーを変えない
//! (guest/gdippgrad.golden)。

use sake::win::api::{Api, api};
use sake_gdiplus_core::brush::calls;

use crate::brush::view;


/// 道のグラデーションの筆の関数。
pub static APIS: [Api; 37] = [
    api!(Gdiplus, "GdipCreatePathGradient", narrow pure(view) calls::gradient::create_path_gradient),
    api!(Gdiplus, "GdipCreatePathGradientFromPath", narrow pure(view) calls::gradient::create_path_gradient_from_path),
    api!(Gdiplus, "GdipCreatePathGradientI", narrow pure(view) calls::gradient::create_path_gradient_i),
    api!(Gdiplus, "GdipGetPathGradientBlend", narrow pure(view) calls::gradient_get::get_path_gradient_blend),
    api!(Gdiplus, "GdipGetPathGradientBlendCount", narrow pure(view) calls::gradient_get::get_path_gradient_blend_count),
    api!(Gdiplus, "GdipGetPathGradientCenterColor", narrow pure(view) calls::gradient_get::get_path_gradient_center_color),
    api!(Gdiplus, "GdipGetPathGradientCenterPoint", narrow pure(view) calls::gradient_get::get_path_gradient_center_point),
    api!(Gdiplus, "GdipGetPathGradientCenterPointI", narrow pure(view) calls::gradient_get::get_path_gradient_center_point_i),
    api!(Gdiplus, "GdipGetPathGradientFocusScales", narrow pure(view) calls::gradient_get::get_path_gradient_focus_scales),
    api!(Gdiplus, "GdipGetPathGradientGammaCorrection", narrow pure(view) calls::gradient_get::get_path_gradient_gamma_correction),
    api!(Gdiplus, "GdipGetPathGradientPath", narrow pure(view) calls::gradient_get::get_path_gradient_path),
    api!(Gdiplus, "GdipGetPathGradientPointCount", narrow pure(view) calls::gradient_get::get_path_gradient_point_count),
    api!(Gdiplus, "GdipGetPathGradientPresetBlend", narrow pure(view) calls::gradient_get::get_path_gradient_preset_blend),
    api!(Gdiplus, "GdipGetPathGradientPresetBlendCount", narrow pure(view) calls::gradient_get::get_path_gradient_preset_blend_count),
    api!(Gdiplus, "GdipGetPathGradientRect", narrow pure(view) calls::gradient_get::get_path_gradient_rect),
    api!(Gdiplus, "GdipGetPathGradientRectI", narrow pure(view) calls::gradient_get::get_path_gradient_rect_i),
    api!(Gdiplus, "GdipGetPathGradientSurroundColorCount", narrow pure(view) calls::gradient_get::get_path_gradient_surround_color_count),
    api!(Gdiplus, "GdipGetPathGradientSurroundColorsWithCount", narrow pure(view) calls::gradient_get::get_path_gradient_surround_colors_with_count),
    api!(Gdiplus, "GdipGetPathGradientTransform", narrow pure(view) calls::gradient_get::get_path_gradient_transform),
    api!(Gdiplus, "GdipGetPathGradientWrapMode", narrow pure(view) calls::gradient_get::get_path_gradient_wrap_mode),
    api!(Gdiplus, "GdipMultiplyPathGradientTransform", narrow pure(view) calls::gradient_set::multiply_path_gradient_transform),
    api!(Gdiplus, "GdipResetPathGradientTransform", narrow pure(view) calls::gradient_set::reset_path_gradient_transform),
    api!(Gdiplus, "GdipRotatePathGradientTransform", narrow pure(view) calls::gradient_set::rotate_path_gradient_transform),
    api!(Gdiplus, "GdipScalePathGradientTransform", narrow pure(view) calls::gradient_set::scale_path_gradient_transform),
    api!(Gdiplus, "GdipSetPathGradientBlend", narrow pure(view) calls::gradient_set::set_path_gradient_blend),
    api!(Gdiplus, "GdipSetPathGradientCenterColor", narrow pure(view) calls::gradient_set::set_path_gradient_center_color),
    api!(Gdiplus, "GdipSetPathGradientCenterPoint", narrow pure(view) calls::gradient_set::set_path_gradient_center_point),
    api!(Gdiplus, "GdipSetPathGradientCenterPointI", narrow pure(view) calls::gradient_set::set_path_gradient_center_point_i),
    api!(Gdiplus, "GdipSetPathGradientFocusScales", narrow pure(view) calls::gradient_set::set_path_gradient_focus_scales),
    api!(Gdiplus, "GdipSetPathGradientGammaCorrection", narrow pure(view) calls::gradient_set::set_path_gradient_gamma_correction),
    api!(Gdiplus, "GdipSetPathGradientLinearBlend", narrow pure(view) calls::gradient_set::set_path_gradient_linear_blend),
    api!(Gdiplus, "GdipSetPathGradientPresetBlend", narrow pure(view) calls::gradient_set::set_path_gradient_preset_blend),
    api!(Gdiplus, "GdipSetPathGradientSigmaBlend", narrow pure(view) calls::gradient_set::set_path_gradient_sigma_blend),
    api!(Gdiplus, "GdipSetPathGradientSurroundColorsWithCount", narrow pure(view) calls::gradient_set::set_path_gradient_surround_colors_with_count),
    api!(Gdiplus, "GdipSetPathGradientTransform", narrow pure(view) calls::gradient_set::set_path_gradient_transform),
    api!(Gdiplus, "GdipSetPathGradientWrapMode", narrow pure(view) calls::gradient_set::set_path_gradient_wrap_mode),
    api!(Gdiplus, "GdipTranslatePathGradientTransform", narrow pure(view) calls::gradient_set::translate_path_gradient_transform),
];
