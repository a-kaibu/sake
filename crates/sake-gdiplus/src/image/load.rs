//! `GdipLoadImageFromStream(ICM)` と `GdipCreateBitmapFromStream(ICM)`。
//!
//! 読み方と画素の持ち直し方は [`sake_gdiplus_rules::loaded`]。色の管理の版も、色の情報の無いファイルでは同じ答え。

use crate::image::sheet::Placed as _;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::loaded::{self, Loaded, Refusal, Shape};

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::image::Image;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use crate::image::sheet::{self, Source};
use crate::needs;
use crate::objects;
use crate::status::{Answer, Status};

/// 流れから絵を読む関数。
pub static APIS: [Api; 4] = [
    api!(Gdiplus, "GdipLoadImageFromStream", load_from_stream),
    api!(Gdiplus, "GdipLoadImageFromStreamICM", load_from_stream_icm),
    api!(Gdiplus, "GdipCreateBitmapFromStream", create_from_stream),
    api!(Gdiplus, "GdipCreateBitmapFromStreamICM", create_from_stream_icm),
];

/// 持ち直した形式の画素の並び。
const fn format_of(shape: Shape) -> PixelFormat {
    match shape {
        Shape::Index1 => PixelFormat::Index1,
        Shape::Index4 => PixelFormat::Index4,
        Shape::Index8 => PixelFormat::Index8,
        Shape::Rgb24 => PixelFormat::Rgb24,
        Shape::Rgb32 => PixelFormat::Rgb32,
        Shape::Argb32 => PixelFormat::Argb32,
    }
}

/// 読んだ絵の画素を写した新しい画素の番号。
///
/// # 契約
/// - 拒む: 画素を確保できなければ OutOfMemory の答え、書けなければその答え、kome の失敗なら `End`
/// - 後: 持ち直した形式の画素とパレットを持つ番号。読んだ元はまだ無い @test(sake::guests gdipload::the_default_host_matches_windows) @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
pub(super) fn copied(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, loaded: &Loaded) -> Result<Result<u32, Reply>, End> {
    let format = format_of(loaded.shape);
    let Some(plane) = sheet::fresh_plane(ctx, format, loaded.size)? else { return Ok(Err(Status::OutOfMemory.reply())) };
    for (y, row) in (0..plane.height).zip(&loaded.rows) {
        let kept = row.get(..plane.span(plane.width)).ok_or_else(|| unsupported(api, GdiplusCase::UnmeasuredImage))?;
        if let Err(reply) = ctx.write_or_raise(plane.place(0, y).0, kept)? {
            return Ok(Err(reply));
        }
    }
    let palette = Palette { flags: loaded.palette.0, colors: loaded.palette.1.clone() };
    Ok(Ok(sheet::add_sheet(ctx, api, (plane, palette, true))?))
}

/// 読んだ絵を物にして `out` へ渡す。流れへの参照は絵が持つ。
///
/// # 契約
/// - 拒む: [`copied`] の拒むもの
/// - 後: 絵を渡して Ok @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
fn keep(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, loaded: &Loaded, (stream, out): (u32, Va)) -> Result<Reply, End> {
    let key = match copied(ctx, api, loaded)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    for _ in 0..loaded.holds {
        needs::count_stream(ctx, api, stream, true)?;
    }
    sheet::sheet_mut(ctx, key)?.source = Some(Source { flags: loaded.flags, stream, holds: loaded.holds, file: None });
    objects::give_object(ctx, api, Image { sheet: key }, out)
}

/// 流れ `stream` の絵を読んで `out` へ渡す。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `ForeignImageStream`、測っていない作りのファイルは `UnmeasuredImage`
/// - 後: 起きていなければ GdiplusNotInitialized、NULL があれば InvalidParameter、読めないファイルは InvalidParameter で出力先に NULL を書き、流れの位置は PNG の署名があれば終わり、他は初め。読めれば絵を渡して Ok @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ゲストの引数はどの値でも
fn open(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (stream, out): (u32, Va)) -> Result<Reply, End> {
    if let Some(status) = objects::refused_pointers(ctx, &[Va::new(stream), out]) {
        return Ok(status.reply());
    }
    let foreign = || unsupported(api, GdiplusCase::ForeignImageStream);
    // 流れの位置にかかわらず、初めから読む。
    needs::stream_position(ctx, api, stream)?.ok_or_else(foreign)?;
    needs::seek_stream(ctx, api, stream, 0)?;
    let data = needs::rest_of_stream(ctx, api, stream)?.ok_or_else(foreign)?;
    let loaded = match loaded::load(&data) {
        Ok(loaded) => loaded,
        Err(Refusal::Invalid) => {
            if !loaded::png_signature(&data) {
                needs::seek_stream(ctx, api, stream, 0)?;
            }
            return objects::give_nothing(ctx, Status::InvalidParameter, out);
        }
        Err(Refusal::Unmeasured) => return Err(unsupported(api, GdiplusCase::UnmeasuredImage)),
    };
    if let Some(header) = loaded.header_only {
        let at = u32::try_from(header).map_err(|_| foreign())?;
        needs::seek_stream(ctx, api, stream, at)?;
    }
    keep(ctx, api, &loaded, (stream, out))
}

/// `GdipLoadImageFromStream(流れ, 出力先)`。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn load_from_stream(ctx: &mut Ctx<'_, '_, Gdiplus>, (stream, out): (Va, Va)) -> Result<Reply, End> {
    open(ctx, "GdipLoadImageFromStream", (stream.get(), out))
}

/// `GdipLoadImageFromStreamICM(流れ, 出力先)`。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn load_from_stream_icm(ctx: &mut Ctx<'_, '_, Gdiplus>, (stream, out): (Va, Va)) -> Result<Reply, End> {
    open(ctx, "GdipLoadImageFromStreamICM", (stream.get(), out))
}

/// `GdipCreateBitmapFromStream(流れ, 出力先)`。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn create_from_stream(ctx: &mut Ctx<'_, '_, Gdiplus>, (stream, out): (Va, Va)) -> Result<Reply, End> {
    open(ctx, "GdipCreateBitmapFromStream", (stream.get(), out))
}

/// `GdipCreateBitmapFromStreamICM(流れ, 出力先)`。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn create_from_stream_icm(ctx: &mut Ctx<'_, '_, Gdiplus>, (stream, out): (Va, Va)) -> Result<Reply, End> {
    open(ctx, "GdipCreateBitmapFromStreamICM", (stream.get(), out))
}
