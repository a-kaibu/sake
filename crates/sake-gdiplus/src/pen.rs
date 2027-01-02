//! GDI+ の線を引くペン (GpPen) の 29 個の関数の表。処理は [`sake_gdiplus_core::pen::calls`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::pen::calls;
use sake_gdiplus_core::pen::calls::{dash, ends};

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::pen::Pen;

/// ペンの関数が借りる状態。
fn pens<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, pens, brushes) = gdiplus.objects.pen_shelf();
    calls::State { running, made, pens, brushes, guest: Guest::new(env, process) }
}

/// ペンの関数。
pub static APIS: [Api; 31] = [
    api!(Gdiplus, "GdipCreatePen1", narrow pure(pens) calls::create_pen),
    api!(Gdiplus, "GdipCreatePen2", narrow pure(pens) calls::create_pen_from_brush),
    api!(Gdiplus, "GdipDeletePen", narrow pure(pens) calls::delete_pen),
    api!(Gdiplus, "GdipClonePen", narrow pure(pens) calls::clone_pen),
    api!(Gdiplus, "GdipSetPenColor", narrow pure(pens) calls::set_pen_color),
    api!(Gdiplus, "GdipSetPenWidth", narrow pure(pens) calls::set_pen_width),
    api!(Gdiplus, "GdipSetPenUnit", narrow pure(pens) calls::set_pen_unit),
    api!(Gdiplus, "GdipGetPenColor", narrow pure(pens) calls::get_pen_color),
    api!(Gdiplus, "GdipGetPenWidth", narrow pure(pens) calls::get_pen_width),
    api!(Gdiplus, "GdipGetPenUnit", narrow pure(pens) calls::get_pen_unit),
    api!(Gdiplus, "GdipGetPenFillType", narrow pure(pens) calls::get_pen_fill_type),
    api!(Gdiplus, "GdipSetPenStartCap", narrow pure(pens) ends::set_pen_start_cap),
    api!(Gdiplus, "GdipSetPenEndCap", narrow pure(pens) ends::set_pen_end_cap),
    api!(Gdiplus, "GdipSetPenDashCap197819", narrow pure(pens) ends::set_pen_dash_cap),
    api!(Gdiplus, "GdipSetPenLineCap197819", narrow pure(pens) ends::set_pen_line_cap),
    api!(Gdiplus, "GdipSetPenLineJoin", narrow pure(pens) ends::set_pen_line_join),
    api!(Gdiplus, "GdipSetPenMiterLimit", narrow pure(pens) ends::set_pen_miter_limit),
    api!(Gdiplus, "GdipSetPenMode", narrow pure(pens) ends::set_pen_mode),
    api!(Gdiplus, "GdipGetPenMode", narrow pure(pens) ends::get_pen_mode),
    api!(Gdiplus, "GdipGetPenStartCap", narrow pure(pens) ends::get_pen_start_cap),
    api!(Gdiplus, "GdipGetPenEndCap", narrow pure(pens) ends::get_pen_end_cap),
    api!(Gdiplus, "GdipGetPenDashCap197819", narrow pure(pens) ends::get_pen_dash_cap),
    api!(Gdiplus, "GdipGetPenLineJoin", narrow pure(pens) ends::get_pen_line_join),
    api!(Gdiplus, "GdipGetPenMiterLimit", narrow pure(pens) ends::get_pen_miter_limit),
    api!(Gdiplus, "GdipSetPenDashStyle", narrow pure(pens) dash::set_dash_style),
    api!(Gdiplus, "GdipGetPenDashStyle", narrow pure(pens) dash::get_dash_style),
    api!(Gdiplus, "GdipSetPenDashArray", narrow pure(pens) dash::set_dash_array),
    api!(Gdiplus, "GdipGetPenDashArray", narrow pure(pens) dash::get_dash_array),
    api!(Gdiplus, "GdipGetPenDashCount", narrow pure(pens) dash::get_dash_count),
    api!(Gdiplus, "GdipSetPenDashOffset", narrow pure(pens) dash::set_dash_offset),
    api!(Gdiplus, "GdipGetPenDashOffset", narrow pure(pens) dash::get_dash_offset),
];
