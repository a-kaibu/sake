//! GDI+ の線を引くペン (GpPen) の 29 個の関数の表。処理は [`sake_gdiplus_core::pen::calls`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::pen::calls;
use sake_gdiplus_core::pen::calls::{compound, custom, dash, ends};

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::pen::Pen;

/// ペンの関数が借りる状態。
fn pens<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, pens, brushes, caps) = gdiplus.objects.pen_shelf();
    calls::State { running, made, pens, brushes, caps, guest: Guest::new(env, process) }
}

/// ペンの関数。
pub static APIS: [Api; 38] = [
    api!(Gdiplus, "GdipCreatePen1", pure(pens) calls::create_pen),
    api!(Gdiplus, "GdipCreatePen2", pure(pens) calls::create_pen_from_brush),
    api!(Gdiplus, "GdipDeletePen", pure(pens) calls::delete_pen),
    api!(Gdiplus, "GdipClonePen", pure(pens) calls::clone_pen),
    api!(Gdiplus, "GdipSetPenColor", pure(pens) calls::set_pen_color),
    api!(Gdiplus, "GdipSetPenWidth", pure(pens) calls::set_pen_width),
    api!(Gdiplus, "GdipSetPenUnit", pure(pens) calls::set_pen_unit),
    api!(Gdiplus, "GdipGetPenColor", pure(pens) calls::get_pen_color),
    api!(Gdiplus, "GdipGetPenWidth", pure(pens) calls::get_pen_width),
    api!(Gdiplus, "GdipGetPenUnit", pure(pens) calls::get_pen_unit),
    api!(Gdiplus, "GdipGetPenFillType", pure(pens) calls::get_pen_fill_type),
    api!(Gdiplus, "GdipSetPenStartCap", pure(pens) ends::set_pen_start_cap),
    api!(Gdiplus, "GdipSetPenEndCap", pure(pens) ends::set_pen_end_cap),
    api!(Gdiplus, "GdipSetPenDashCap197819", pure(pens) ends::set_pen_dash_cap),
    api!(Gdiplus, "GdipSetPenLineCap197819", pure(pens) ends::set_pen_line_cap),
    api!(Gdiplus, "GdipSetPenLineJoin", pure(pens) ends::set_pen_line_join),
    api!(Gdiplus, "GdipSetPenMiterLimit", pure(pens) ends::set_pen_miter_limit),
    api!(Gdiplus, "GdipSetPenMode", pure(pens) ends::set_pen_mode),
    api!(Gdiplus, "GdipSetPenCustomStartCap", pure(pens) custom::set_custom_start_cap),
    api!(Gdiplus, "GdipSetPenCustomEndCap", pure(pens) custom::set_custom_end_cap),
    api!(Gdiplus, "GdipGetPenCustomStartCap", pure(pens) custom::get_custom_start_cap),
    api!(Gdiplus, "GdipGetPenCustomEndCap", pure(pens) custom::get_custom_end_cap),
    api!(Gdiplus, "GdipSetPenCompoundArray", pure(pens) compound::set_compound_array),
    api!(Gdiplus, "GdipGetPenCompoundCount", pure(pens) compound::get_compound_count),
    api!(Gdiplus, "GdipGetPenCompoundArray", pure(pens) compound::get_compound_array),
    api!(Gdiplus, "GdipGetPenMode", pure(pens) ends::get_pen_mode),
    api!(Gdiplus, "GdipGetPenStartCap", pure(pens) ends::get_pen_start_cap),
    api!(Gdiplus, "GdipGetPenEndCap", pure(pens) ends::get_pen_end_cap),
    api!(Gdiplus, "GdipGetPenDashCap197819", pure(pens) ends::get_pen_dash_cap),
    api!(Gdiplus, "GdipGetPenLineJoin", pure(pens) ends::get_pen_line_join),
    api!(Gdiplus, "GdipGetPenMiterLimit", pure(pens) ends::get_pen_miter_limit),
    api!(Gdiplus, "GdipSetPenDashStyle", pure(pens) dash::set_dash_style),
    api!(Gdiplus, "GdipGetPenDashStyle", pure(pens) dash::get_dash_style),
    api!(Gdiplus, "GdipSetPenDashArray", pure(pens) dash::set_dash_array),
    api!(Gdiplus, "GdipGetPenDashArray", pure(pens) dash::get_dash_array),
    api!(Gdiplus, "GdipGetPenDashCount", pure(pens) dash::get_dash_count),
    api!(Gdiplus, "GdipSetPenDashOffset", pure(pens) dash::set_dash_offset),
    api!(Gdiplus, "GdipGetPenDashOffset", pure(pens) dash::get_dash_offset),
];
