//! 絵の一つの画素を読み書きする関数。どの関数も最後のエラーを変えない (guest/gdipbmp.golden)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::{Color, Coord, GpImage};
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::image::convert;
use crate::win::gdiplus::image::palette::Palette;
use crate::win::gdiplus::image::sheet::{self, Plane};
use crate::win::gdiplus::image::turn::{pixel, set_pixel};
use crate::win::gdiplus::status::Status;

/// 画素の関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipBitmapGetPixel", get_pixel),
    api!(Gdiplus, "GdipBitmapSetPixel", put_pixel),
];

/// 画素 (`x`, `y`) を含むバイトを読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: バイトの番地と、その中の画素の位置と、バイトの並び。画素が絵の外か、画素に大きさが無ければ InvalidParameter、触れられなければ access violation の答え @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 位置はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &Plane, (u32, u32)) -> Result<Result<(Va, u32, Vec<u8>), Reply>, End>)]
fn pixel_bytes(ctx: &mut Ctx<'_, '_, Gdiplus>, plane: &Plane, (x, y): (u32, u32)) -> Result<Result<(Va, u32, Vec<u8>), Reply>, End> {
    if x >= plane.width || y >= plane.height || !plane.format.has_size() {
        return Ok(Err(Status::InvalidParameter.reply()));
    }
    let (at, index) = plane.place(x, y);
    let mut bytes = vec![0; plane.span(1)];
    let read = abi::batch(ctx.process(), ctx.env(), |memory| memory.read(at, &mut bytes))?;
    Ok(ctx.or_raise(read).map(|()| (at, index, bytes)))
}

/// `GdipBitmapGetPixel(絵, x, y, 出力先)`。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: 絵か出力先が NULL か、画素が絵の外か、色の並びが灰色・四色・決まっていないなら InvalidParameter、貸し出していれば WrongState (か Win32Error) で、出力先に触れない。他は不透明度を掛けない色を書いて Ok。色の並びで拒むとき、Windows の出力先の値は実行ごとに変わるので、答えの一部としない。分け合う画素は分けない @test(sake::guests gdipbmp::the_default_host_matches_windows) @test(sake::guests gdipbusy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Coord, Coord, Va)) -> Result<Reply, End>)]
fn get_pixel(ctx: &mut Ctx<'_, '_, Gdiplus>, (bitmap, x, y, out): (GpImage, Coord, Coord, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let (plane, palette) = match sheet::held_sheet(ctx, "GdipBitmapGetPixel", bitmap.0)? {
        Ok(sheet) if sheet.loan.is_some() => return Ok(sheet.busy.reply()),
        Ok(sheet) => (sheet.plane, if sheet.plane.format.indexed() { sheet.palette.clone() } else { Palette::default() }),
        Err(status) => return Ok(status.reply()),
    };
    let (_, index, bytes) = match pixel_bytes(ctx, &plane, (x.0.cast_unsigned(), y.0.cast_unsigned()))? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    match pixel(plane.format, &bytes, index).and_then(|value| convert::color_of(plane.format, value, &palette)) {
        Some(color) => Ok(ctx.write_or_raise(out, &color)?.err().unwrap_or(Status::Ok.reply())),
        None => Ok(Status::InvalidParameter.reply()),
    }
}

/// `GdipBitmapSetPixel(絵, x, y, 色)`。
///
/// # 契約
/// - 拒む: [`sheet::sole_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: 絵が NULL なら InvalidParameter。他は、拒むときも先に [`sheet::sole_sheet`] で画素を分け、貸し出していれば WrongState (か Win32Error)、画素が絵の外か、色の並びが灰色・四色・決まっていないなら InvalidParameter、他は絵の色の並びに直して書いて Ok @test(sake::guests gdipbmp::the_default_host_matches_windows) @test(sake::guests gdipshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Coord, Coord, Color)) -> Result<Reply, End>)]
fn put_pixel(ctx: &mut Ctx<'_, '_, Gdiplus>, (bitmap, x, y, color): (GpImage, Coord, Coord, Color)) -> Result<Reply, End> {
    let key = match sheet::sole_sheet(ctx, "GdipBitmapSetPixel", bitmap.0)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let sheet = sheet::sheet_at(ctx, key)?;
    if sheet.loan.is_some() {
        return Ok(sheet.busy.reply());
    }
    let plane = sheet.plane;
    let Some(value) = convert::value_of(plane.format, color.0.to_le_bytes(), |color| sheet.palette.nearest(plane.format, color)) else { return Ok(Status::InvalidParameter.reply()) };
    let (at, index, mut bytes) = match pixel_bytes(ctx, &plane, (x.0.cast_unsigned(), y.0.cast_unsigned()))? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    match set_pixel(plane.format, &mut bytes, index, value) {
        Some(()) => Ok(ctx.write_or_raise(at, &bytes)?.err().unwrap_or(Status::Ok.reply())),
        None => Ok(Status::InvalidParameter.reply()),
    }
}
