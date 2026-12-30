//! GDI+ の線を引くペン (GpPen) の 2 個の関数の表。処理は [`sake_gdiplus_core::pen::calls`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::pen::calls;

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::pen::{PIXEL, Pen, Spec};

/// ペンの関数が借りる状態。
fn pens<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, pens) = gdiplus.objects.pen_shelf();
    calls::State { running, made, pens, guest: Guest::new(env, process) }
}

/// ペンの関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipCreatePen1", narrow pure(pens) calls::create_pen),
    api!(Gdiplus, "GdipDeletePen", narrow pure(pens) calls::delete_pen),
];
