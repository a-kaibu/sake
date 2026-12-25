//! 描く先に合わせた絵と、絵から作る GDI のビットマップ。

#[cfg(kani)]
mod proofs;

use sake_cpu::exec::MemFault;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::{Color, Extent, GpGraphics, GpImage};
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::graphics::Graphics;
use crate::win::gdiplus::image::Image;
use crate::win::gdiplus::image::convert::{Way, premultiplied};
use crate::win::gdiplus::image::format::PixelFormat;
use crate::win::gdiplus::image::palette::Palette;
use crate::win::gdiplus::image::sheet::{self, Plane};
use crate::win::gdiplus::image::turn::{self, Side};
use crate::win::gdiplus::needs;
use crate::win::gdiplus::objects;
use crate::win::gdiplus::status::Status;

/// 絵とビットマップの関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipCreateBitmapFromGraphics", create_bitmap_from_graphics),
    api!(Gdiplus, "GdipCreateHBITMAPFromBitmap", create_bitmap_handle),
];

/// 不透明度を掛けた画素 `pixel` (青・緑・赤・不透明度) を、背景の色 `background` に重ねた画素。
///
/// # 契約
/// - 後: 不透明度は画素のまま。不透明度が 0 なら背景の成分で、他は、背景の成分に残りの不透明度を掛けて足し、255 で止めた値 @kani(gdiplus_laid_pixels) @test(sake::guests gdiphbm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 成分はどの値でも
fn over([blue, green, red, alpha]: [u8; 4], [under_blue, under_green, under_red, _]: [u8; 4]) -> [u8; 4] {
    let mix = |top: u8, under: u8| if alpha == 0 { under } else { top.saturating_add(premultiplied(under, u8::MAX.saturating_sub(alpha))) };
    [mix(blue, under_blue), mix(green, under_green), mix(red, under_red), alpha]
}

/// `plane` の、不透明度を掛けた 32 ビットの色の画素を全て、背景の色 `background` に重ねる。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: どの画素も [`over`] の答え。触れられなければその失敗 @test(sake::guests gdiphbm::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を書く途中で止まる
///
/// 篩型で絞らない: 色はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &Plane, u32) -> Result<Result<(), MemFault>, End>)]
fn lay_over(ctx: &mut Ctx<'_, '_, Gdiplus>, plane: &Plane, background: u32) -> Result<Result<(), MemFault>, End> {
    let under = background.to_le_bytes();
    abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut row = vec![0; plane.span(plane.width)];
        for y in 0..plane.height {
            let (at, _) = plane.place(0, y);
            memory.read(at, &mut row)?;
            for pixel in row.as_chunks_mut::<4>().0 {
                *pixel = over(*pixel, under);
            }
            memory.write(at, &row)?;
        }
        Ok(())
    })
}

/// `GdipCreateBitmapFromGraphics(幅, 高さ, 描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`objects::give_object`] と [`sheet::add_sheet`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter で出力先に触れない。[`sheet::fresh_plane`] が拒む大きさなら NULL を書いて InvalidParameter、他は、不透明度を掛けた 32 ビットの色の、全て 0 の絵のポインタを書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Extent, Extent, GpGraphics, Va)) -> Result<Reply, End>)]
fn create_bitmap_from_graphics(ctx: &mut Ctx<'_, '_, Gdiplus>, (width, height, graphics, out): (Extent, Extent, GpGraphics, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateBitmapFromGraphics";
    if let Err(status) = objects::held_for_output::<Graphics>(ctx, API, graphics.0, out)? {
        return Ok(status.reply());
    }
    let Some(plane) = sheet::fresh_plane(ctx, PixelFormat::Pargb32, (width.0.cast_unsigned(), height.0.cast_unsigned()))? else {
        return objects::give_nothing(ctx, Status::InvalidParameter, out);
    };
    let sheet = sheet::add_sheet(ctx, API, (plane, Palette::default(), true))?;
    objects::give_object(ctx, API, Image { sheet }, out)
}

/// `GdipCreateHBITMAPFromBitmap(絵, HBITMAP の出力先, 背景の色)`。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`]・[`needs::section`]・[`turn::turn_area`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、絵か出力先が NULL か、不透明度を掛けた 32 ビットの色に変換できない並びなら InvalidParameter で出力先に触れない。他は、[`over`] で背景に重ねた画素を下の行から並べた 32 ビットの DIB のハンドルを書いて Ok。絵は貸し出していてもよい @test(sake::guests gdiphbm::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    if !turn::reads_as(PixelFormat::Pargb32, (plane.format, &palette)) {
        return Ok(Status::InvalidParameter.reply());
    }
    let (handle, bits) = needs::section(ctx, API, (plane.width, plane.height))?;
    let row = plane.width.wrapping_mul(4);
    let last = bits.get().wrapping_add(plane.height.wrapping_sub(1).wrapping_mul(row));
    let copy = Plane { format: PixelFormat::Pargb32, width: plane.width, height: plane.height, stride: row.wrapping_neg(), scan0: last };
    let sides = (&Side { plane, corner: (0, 0), palette }, &Side { plane: copy, corner: (0, 0), palette: Palette::default() });
    if let Err(reply) = turn::turn_area(ctx, Way::Read, sides, (plane.width, plane.height))? {
        return Ok(reply);
    }
    let laid = lay_over(ctx, &copy, background.0)?;
    if let Err(reply) = ctx.or_raise(laid) {
        return Ok(reply);
    }
    Ok(ctx.write_or_raise(out, &handle.to_le_bytes())?.err().unwrap_or(Status::Ok.reply()))
}
