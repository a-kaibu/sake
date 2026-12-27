//! GDI+ の道のグラデーションの筆 (GpPathGradient) の 37 個の関数。
//!
//! 作る計算は [`rules`] に、他の種類の筆と共通の部分は `kind`・`blend`・`turning` にある。どの関数も最後のエラーを変えない
//! (guest/gdippgrad.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Bool32, Color, DataLength, EnumNumber, GpBrush, GpMatrix, GpPath};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use crate::Gdiplus;
use crate::brush::Brush;
use crate::brush::blend::{Blended, Pairs, give_blend, replace_blend, reshape_blend, tell_count};
use sake_gdiplus_rules::blend::Blend;
use crate::brush::kind::{Kind, change_kind, held_kind, tell_kind};
use crate::brush::turning::{Turning, give_turn, multiply_turn, set_turn, straighten_brush, turn_brush};
use crate::matrix::Matrix;
use crate::objects::{self, Point, whole};
use crate::path::Path;
use sake_vector::real::Real;
use crate::status::{Answer, Status};

use sake_gdiplus_rules::path_gradient::{CLAMP, Fresh};

mod create;
mod getters;
mod setters;

use create::{gdip_create_path_gradient, gdip_create_path_gradient_from_path, gdip_create_path_gradient_i};
use getters::{gdip_get_path_gradient_blend, gdip_get_path_gradient_blend_count, gdip_get_path_gradient_center_color, gdip_get_path_gradient_center_point, gdip_get_path_gradient_center_point_i, gdip_get_path_gradient_focus_scales, gdip_get_path_gradient_gamma_correct_ion, gdip_get_path_gradient_path, gdip_get_path_gradient_point_count, gdip_get_path_gradient_preset_blend, gdip_get_path_gradient_preset_blend_count, gdip_get_path_gradient_rect, gdip_get_path_gradient_rect_i, gdip_get_path_gradient_surround_color_count, gdip_get_path_gradient_surround_colors_with_count, gdip_get_path_gradient_transform, gdip_get_path_gradient_wrap_mode};
use setters::{gdip_multiply_path_gradient_transform, gdip_reset_path_gradient_transform, gdip_rotate_path_gradient_transform, gdip_scale_path_gradient_transform, gdip_set_path_gradient_blend, gdip_set_path_gradient_center_color, gdip_set_path_gradient_center_point, gdip_set_path_gradient_center_point_i, gdip_set_path_gradient_focus_scales, gdip_set_path_gradient_gamma_correct_ion, gdip_set_path_gradient_linear_blend, gdip_set_path_gradient_preset_blend, gdip_set_path_gradient_sigma_blend, gdip_set_path_gradient_surround_colors_with_count, gdip_set_path_gradient_transform, gdip_set_path_gradient_wrap_mode, gdip_translate_path_gradient_transform};
pub(crate) use sake_gdiplus_rules::path_gradient::PathGradient;

/// 道のグラデーションの筆の関数。
pub static APIS: [Api; 37] = [
    api!(Gdiplus, "GdipCreatePathGradient", gdip_create_path_gradient),
    api!(Gdiplus, "GdipCreatePathGradientFromPath", gdip_create_path_gradient_from_path),
    api!(Gdiplus, "GdipCreatePathGradientI", gdip_create_path_gradient_i),
    api!(Gdiplus, "GdipGetPathGradientBlend", gdip_get_path_gradient_blend),
    api!(Gdiplus, "GdipGetPathGradientBlendCount", gdip_get_path_gradient_blend_count),
    api!(Gdiplus, "GdipGetPathGradientCenterColor", gdip_get_path_gradient_center_color),
    api!(Gdiplus, "GdipGetPathGradientCenterPoint", gdip_get_path_gradient_center_point),
    api!(Gdiplus, "GdipGetPathGradientCenterPointI", gdip_get_path_gradient_center_point_i),
    api!(Gdiplus, "GdipGetPathGradientFocusScales", gdip_get_path_gradient_focus_scales),
    api!(Gdiplus, "GdipGetPathGradientGammaCorrection", gdip_get_path_gradient_gamma_correct_ion),
    api!(Gdiplus, "GdipGetPathGradientPath", gdip_get_path_gradient_path),
    api!(Gdiplus, "GdipGetPathGradientPointCount", gdip_get_path_gradient_point_count),
    api!(Gdiplus, "GdipGetPathGradientPresetBlend", gdip_get_path_gradient_preset_blend),
    api!(Gdiplus, "GdipGetPathGradientPresetBlendCount", gdip_get_path_gradient_preset_blend_count),
    api!(Gdiplus, "GdipGetPathGradientRect", gdip_get_path_gradient_rect),
    api!(Gdiplus, "GdipGetPathGradientRectI", gdip_get_path_gradient_rect_i),
    api!(Gdiplus, "GdipGetPathGradientSurroundColorCount", gdip_get_path_gradient_surround_color_count),
    api!(Gdiplus, "GdipGetPathGradientSurroundColorsWithCount", gdip_get_path_gradient_surround_colors_with_count),
    api!(Gdiplus, "GdipGetPathGradientTransform", gdip_get_path_gradient_transform),
    api!(Gdiplus, "GdipGetPathGradientWrapMode", gdip_get_path_gradient_wrap_mode),
    api!(Gdiplus, "GdipMultiplyPathGradientTransform", gdip_multiply_path_gradient_transform),
    api!(Gdiplus, "GdipResetPathGradientTransform", gdip_reset_path_gradient_transform),
    api!(Gdiplus, "GdipRotatePathGradientTransform", gdip_rotate_path_gradient_transform),
    api!(Gdiplus, "GdipScalePathGradientTransform", gdip_scale_path_gradient_transform),
    api!(Gdiplus, "GdipSetPathGradientBlend", gdip_set_path_gradient_blend),
    api!(Gdiplus, "GdipSetPathGradientCenterColor", gdip_set_path_gradient_center_color),
    api!(Gdiplus, "GdipSetPathGradientCenterPoint", gdip_set_path_gradient_center_point),
    api!(Gdiplus, "GdipSetPathGradientCenterPointI", gdip_set_path_gradient_center_point_i),
    api!(Gdiplus, "GdipSetPathGradientFocusScales", gdip_set_path_gradient_focus_scales),
    api!(Gdiplus, "GdipSetPathGradientGammaCorrection", gdip_set_path_gradient_gamma_correct_ion),
    api!(Gdiplus, "GdipSetPathGradientLinearBlend", gdip_set_path_gradient_linear_blend),
    api!(Gdiplus, "GdipSetPathGradientPresetBlend", gdip_set_path_gradient_preset_blend),
    api!(Gdiplus, "GdipSetPathGradientSigmaBlend", gdip_set_path_gradient_sigma_blend),
    api!(Gdiplus, "GdipSetPathGradientSurroundColorsWithCount", gdip_set_path_gradient_surround_colors_with_count),
    api!(Gdiplus, "GdipSetPathGradientTransform", gdip_set_path_gradient_transform),
    api!(Gdiplus, "GdipSetPathGradientWrapMode", gdip_set_path_gradient_wrap_mode),
    api!(Gdiplus, "GdipTranslatePathGradientTransform", gdip_translate_path_gradient_transform),
];

/// 点の並びから作った筆の、中心の色 (不透明な黒)。
const BLACK: u32 = 0xff00_0000;
/// 道から作った筆の、中心の色 (不透明な白)。
const WHITE: u32 = 0xffff_ffff;

impl Turning for PathGradient {
    fn turned(&mut self) -> &mut Matrix {
        &mut self.matrix
    }
}

impl Blended for PathGradient {
    fn blend(&self) -> &Blend {
        &self.blend
    }

    fn set_blend(&mut self, blend: Blend) {
        self.blend = blend.through_mirror();
    }
}

