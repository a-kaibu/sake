//! GDI+ の線を引くペン (GpPen) の 11 個の関数の表。処理は [`sake_gdiplus_core::pen::calls`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::pen::calls;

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
pub static APIS: [Api; 11] = [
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
];
