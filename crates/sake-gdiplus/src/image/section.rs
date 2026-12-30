//! 描く先に合わせた絵と、絵から作る GDI のビットマップ。

use crate::image::sheet::Placed as _;
use sake_geom::Size;
use sake_cpu::exec::MemFault;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{Color, GpImage};
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use crate::Gdiplus;
use crate::image::view;
use sake_gdiplus_core::image::create;
use sake_gdiplus_core::image::turn::{Side, reads_as, turn_area};
use sake::win::step::{Guest, halted};
use sake_gdiplus_rules::pixel::convert::Way;
use sake_gdiplus_rules::pixel::over::{Background, Over};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use crate::image::sheet::{self, Plane};
use crate::needs;
use crate::objects;
use crate::status::{Answer, Status};

/// 絵とビットマップの関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipCreateBitmapFromGraphics", narrow step(view) create::CreateFromGraphics),
    api!(Gdiplus, "GdipCreateHBITMAPFromBitmap", create_bitmap_handle),
];

/// `plane` の、不透明度を掛けた 32 ビットの色の画素を全て、背景の色 `background` に重ねる。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: どの画素も [`Over::onto`] の答え。触れられなければその失敗 @test(sake::guests gdiphbm::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &Plane, u32) -> Result<Result<(), MemFault>, End>)]
fn lay_over(ctx: &mut Ctx<'_, '_, Gdiplus>, plane: &Plane, background: u32) -> Result<Result<(), MemFault>, End> {
    let under = Background(background.to_le_bytes());
    abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut row = vec![0; plane.span(plane.width)];
        for y in 0..plane.height {
            let (at, _) = plane.place(0, y);
            memory.read(at, &mut row)?;
            for pixel in row.as_chunks_mut::<4>().0 {
                *pixel = Over(*pixel).onto(under);
            }
            memory.write(at, &row)?;
        }
        Ok(())
    })
}

/// `GdipCreateHBITMAPFromBitmap(絵, HBITMAP の出力先, 背景の色)`。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`]・[`needs::section`]・[`turn::turn_area`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、絵か出力先が NULL か、不透明度を掛けた 32 ビットの色に変換できない並びなら InvalidParameter で出力先に触れない。他は、[`over`] で背景に重ねた画素を下の行から並べた 32 ビットの DIB のハンドルを書いて Ok。絵は貸し出していてもよい @test(sake::guests gdiphbm::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va, Color)) -> Result<Reply, End>)]
fn create_bitmap_handle(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out, background): (GpImage, Va, Color)) -> Result<Reply, End> {
    const API: &str = "GdipCreateHBITMAPFromBitmap";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    let (plane, palette) = match sheet::held_sheet(ctx, API, image.0)? {
        Ok(sheet) => (sheet.plane, sheet.palette.clone()),
        Err(status) => return Ok(status.reply()),
    };
    if !reads_as(PixelFormat::Pargb32, (plane.format, &palette)) {
        return Ok(Status::InvalidParameter.reply());
    }
    let (handle, bits) = needs::section(ctx, API, (plane.width, plane.height))?;
    let copy = Plane::upended(Size { width: plane.width, height: plane.height }, bits.get());
    let sides = (&Side { plane, corner: (0, 0), palette }, &Side { plane: copy, corner: (0, 0), palette: Palette::default() });
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    if let Err(halt) = turn_area(&mut Guest::new(env, process), Way::Read, sides, Size { width: plane.width, height: plane.height }) {
        return halted(API, ctx.at(), halt);
    }
    let laid = lay_over(ctx, &copy, background.0)?;
    if let Err(reply) = ctx.or_raise(laid) {
        return Ok(reply);
    }
    Ok(Reply::after(ctx.write_or_raise(out, &handle.to_le_bytes())?, Status::Ok.reply()))
}
