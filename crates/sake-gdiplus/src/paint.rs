//! GDI+ の塗り・線・絵を描く関数の表。処理は [`sake_gdiplus_core::paint`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::paint::{State, calls, picture};

use crate::Gdiplus;

/// 描く関数が借りる状態。
pub(super) fn painting<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> State<'a> {
    let process = ctx.process();
    let (gdiplus, under, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let tables = gdiplus.objects.painting_shelf();
    let image = sake_gdiplus_core::image::calls::State { running, pixels: &mut gdiplus.pixels, made: tables.made, graphics: tables.graphics, images: tables.images, sheets: &mut gdiplus.sheets, guest: Guest::new(env, process) };
    State { image, brushes: tables.brushes, pens: tables.pens, attributes: tables.attributes, gdi: &mut under.gdi }
}

/// 塗り・線・絵の関数。
pub static APIS: [Api; 14] = [
    api!(Gdiplus, "GdipDrawLineI", narrow step(painting) calls::DrawLineI),
    api!(Gdiplus, "GdipFillRectangle", narrow step(painting) calls::FillRectangle),
    api!(Gdiplus, "GdipGraphicsClear", narrow step(painting) calls::GraphicsClear),
    api!(Gdiplus, "GdipFillRectangleI", narrow step(painting) calls::FillRectangleI),
    api!(Gdiplus, "GdipDrawImage", narrow step(painting) picture::calls::DrawImage),
    api!(Gdiplus, "GdipDrawImageI", narrow step(painting) picture::calls::DrawImageI),
    api!(Gdiplus, "GdipDrawImageRect", narrow step(painting) picture::calls::DrawImageRect),
    api!(Gdiplus, "GdipDrawImageRectI", narrow step(painting) picture::calls::DrawImageRectI),
    api!(Gdiplus, "GdipDrawImageRectRect", narrow step(painting) picture::calls::DrawImageRectRect),
    api!(Gdiplus, "GdipDrawImageRectRectI", narrow step(painting) picture::calls::DrawImageRectRectI),
    api!(Gdiplus, "GdipDrawImagePoints", narrow step(painting) picture::calls::DrawImagePoints),
    api!(Gdiplus, "GdipDrawImagePointsI", narrow step(painting) picture::calls::DrawImagePointsI),
    api!(Gdiplus, "GdipDrawImagePointsRect", narrow step(painting) picture::calls::DrawImagePointsRect),
    api!(Gdiplus, "GdipDrawImagePointsRectI", narrow step(painting) picture::calls::DrawImagePointsRectI),
];
