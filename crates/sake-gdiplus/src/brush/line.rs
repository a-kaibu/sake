//! GDI+ の線のグラデーションの筆 (GpLineGradient) の 29 個の関数。
//!
//! 作る計算は [`rules`] に、他の種類の筆と共通の部分は `kind`・`blend`・`turning` にある。どの関数も最後のエラーを変えない (guest/gdipline.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{Bool32, Color, DataLength, EnumNumber, GpBrush, GpMatrix};
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use crate::Gdiplus;
use crate::brush::Brush;
use crate::brush::blend::{Blended, Pairs, give_blend, replace_blend, reshape_blend, tell_count};
use sake_gdiplus_rules::blend::Blend;
use crate::brush::kind::{change_kind, tell_kind};
use crate::brush::turning::{Turning, give_turn, multiply_turn, set_turn, straighten_brush, turn_brush};
use crate::matrix::Matrix;
use crate::objects::{self, Point, whole};
use sake_vector::real::Real;
use crate::status::{Answer, Status};

pub(crate) use sake_gdiplus_rules::line::Line;
use sake_gdiplus_rules::line::{mode_angle, wraps};

mod create;
mod getters;
mod setters;

use create::{create_line_brush, create_line_brush_i, create_line_brush_from_rect, create_line_brush_from_rect_i, create_line_brush_from_rect_with_angle, create_line_brush_from_rect_with_angle_i};
use getters::{get_line_rect, get_line_rect_i, get_line_colors, get_line_gamma_correction, get_line_wrap_mode, get_line_blend_count, get_line_preset_blend_count, get_line_blend, get_line_preset_blend, get_line_transform};
use setters::{set_line_colors, set_line_gamma_correction, set_line_wrap_mode, set_line_linear_blend, set_line_sigma_blend, reset_line_transform, translate_line_transform, scale_line_transform, rotate_line_transform, set_line_blend, set_line_preset_blend, set_line_transform, multiply_line_transform};

/// 線のグラデーションの筆の関数。
pub static APIS: [Api; 29] = [
    api!(Gdiplus, "GdipCreateLineBrush", create_line_brush),
    api!(Gdiplus, "GdipCreateLineBrushFromRect", create_line_brush_from_rect),
    api!(Gdiplus, "GdipCreateLineBrushFromRectI", create_line_brush_from_rect_i),
    api!(Gdiplus, "GdipCreateLineBrushFromRectWithAngle", create_line_brush_from_rect_with_angle),
    api!(Gdiplus, "GdipCreateLineBrushFromRectWithAngleI", create_line_brush_from_rect_with_angle_i),
    api!(Gdiplus, "GdipCreateLineBrushI", create_line_brush_i),
    api!(Gdiplus, "GdipGetLineBlend", get_line_blend),
    api!(Gdiplus, "GdipGetLineBlendCount", get_line_blend_count),
    api!(Gdiplus, "GdipGetLineColors", get_line_colors),
    api!(Gdiplus, "GdipGetLineGammaCorrection", get_line_gamma_correction),
    api!(Gdiplus, "GdipGetLinePresetBlend", get_line_preset_blend),
    api!(Gdiplus, "GdipGetLinePresetBlendCount", get_line_preset_blend_count),
    api!(Gdiplus, "GdipGetLineRect", get_line_rect),
    api!(Gdiplus, "GdipGetLineRectI", get_line_rect_i),
    api!(Gdiplus, "GdipGetLineTransform", get_line_transform),
    api!(Gdiplus, "GdipGetLineWrapMode", get_line_wrap_mode),
    api!(Gdiplus, "GdipMultiplyLineTransform", multiply_line_transform),
    api!(Gdiplus, "GdipResetLineTransform", reset_line_transform),
    api!(Gdiplus, "GdipRotateLineTransform", rotate_line_transform),
    api!(Gdiplus, "GdipScaleLineTransform", scale_line_transform),
    api!(Gdiplus, "GdipSetLineBlend", set_line_blend),
    api!(Gdiplus, "GdipSetLineColors", set_line_colors),
    api!(Gdiplus, "GdipSetLineGammaCorrection", set_line_gamma_correction),
    api!(Gdiplus, "GdipSetLineLinearBlend", set_line_linear_blend),
    api!(Gdiplus, "GdipSetLinePresetBlend", set_line_preset_blend),
    api!(Gdiplus, "GdipSetLineSigmaBlend", set_line_sigma_blend),
    api!(Gdiplus, "GdipSetLineTransform", set_line_transform),
    api!(Gdiplus, "GdipSetLineWrapMode", set_line_wrap_mode),
    api!(Gdiplus, "GdipTranslateLineTransform", translate_line_transform),
];

impl Turning for Line {
    fn turned(&mut self) -> &mut Matrix {
        &mut self.matrix
    }
}

impl Blended for Line {
    fn blend(&self) -> &Blend {
        &self.blend
    }

    fn set_blend(&mut self, blend: Blend) {
        self.blend = blend;
    }
}

