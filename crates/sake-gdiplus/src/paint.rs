//! GDI+ の塗り・線・絵を描く関数の表。処理は [`sake_gdiplus_core::paint`] にある。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, ended};
use sake_gdiplus_core::paint::print::{Print, print as printed};
use sake_gdiplus_core::paint::{Drawn, State, calls, picture};
use sake_gdiplus_rules::graphics::Graphics;
use sake_winapi::step::Halt;

use crate::Gdiplus;
use crate::image::sheet;
use crate::status::Answer as _;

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

/// 描く先 `held` に文字 `letters` を描く。
///
/// # 契約
/// - 拒む: [`printed`] の拒むもの、絵を分ける [`sheet::sole_sheet`] の拒むもの
/// - 後: [`printed`] の状態。画素に触れられなければ access violation の答え @test(sake::guests gdipstr::the_default_host_matches_windows) @test(sake::guests gdipbusy::the_default_host_matches_windows)
pub(super) fn print(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, held: &Graphics, letters: &Print) -> Result<Reply, End> {
    loop {
        match printed(&mut painting(ctx), held, letters) {
            Ok(Drawn::Done(status)) => return Ok(status.reply()),
            Ok(Drawn::Split(image)) => {
                if let Err(reply) = sheet::sole_sheet(ctx, api, image)? {
                    return Ok(reply);
                }
            }
            Err(Halt::Fault(fault)) => {
                return match ctx.or_raise(Err(fault)) {
                    Err(reply) => Ok(reply),
                    Ok(()) => Err(ended(api, Halt::Fault(fault))),
                };
            }
            Err(halt) => return Err(ended(api, halt)),
        }
    }
}
