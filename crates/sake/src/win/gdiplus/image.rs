//! GDI+ の絵 (GpImage・GpBitmap) を作る関数と、その値を読む関数。確保に失敗したときの他は、どの関数も最後のエラーを変えない
//! (guest/gdipbmp.golden)。

pub(super) mod convert;
pub(super) mod format;
pub(super) mod lock;
pub(super) mod palette;
pub(super) mod part;
pub(super) mod pixel;
pub(super) mod sheet;
pub(super) mod section;
pub(super) mod turn;

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{DataLength, Extent, GpImage, Number};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::image::format::PixelFormat;
use crate::win::gdiplus::image::palette::Palette;
use crate::win::gdiplus::image::sheet::{Plane, Sheet};
use crate::win::gdiplus::objects::{self, whole};
use crate::win::gdiplus::status::Status;

/// 絵の関数。
pub static APIS: [Api; 12] = [
    api!(Gdiplus, "GdipCloneImage", typed clone_image),
    api!(Gdiplus, "GdipCreateBitmapFromScan0", typed create_bitmap),
    api!(Gdiplus, "GdipDisposeImage", typed dispose_image),
    api!(Gdiplus, "GdipGetImageDimension", typed get_dimension),
    api!(Gdiplus, "GdipGetImageFlags", typed get_flags),
    api!(Gdiplus, "GdipGetImageHeight", typed get_height),
    api!(Gdiplus, "GdipGetImagePalette", typed get_palette),
    api!(Gdiplus, "GdipGetImagePaletteSize", typed get_palette_size),
    api!(Gdiplus, "GdipGetImagePixelFormat", typed get_format),
    api!(Gdiplus, "GdipGetImageType", typed get_type),
    api!(Gdiplus, "GdipGetImageWidth", typed get_width),
    api!(Gdiplus, "GdipSetImagePalette", typed set_palette),
];

/// 絵の種類 (ImageTypeBitmap)。
const BITMAP: u32 = 1;
/// パレットの色の数の最大。
const MOST_COLORS: u32 = 256;

/// 絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Image {
    /// 画素の番号 ([`sheet`])。
    pub(in crate::win::gdiplus) sheet: u32,
}

/// `image` と同じ画素を分け合う絵を一つ増やす。
///
/// # 契約
/// - 拒む: [`sheet::share_sheet`] の拒むもの
/// - 後: 分け合う絵の数が一つ増える @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(super) fn share_image(ctx: &mut Ctx<'_, '_, Gdiplus>, image: Image) -> Result<(), End> {
    sheet::share_sheet(ctx, image.sheet)
}

/// ポインタ `handle` の絵に描けるか。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの
/// - 後: NULL なら InvalidParameter、他は [`PixelFormat::paints`] @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
pub(super) fn paintable(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<bool, Status>, End> {
    Ok(sheet::held_sheet(ctx, api, handle)?.map(|sheet| sheet.plane.format.paints()))
}

/// `image` を捨てる。
///
/// # 契約
/// - 拒む: [`sheet::leave_sheet`] の拒むもの
/// - 後: 分け合う絵の数が一つ減り、無くなれば画素を返す @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを返す途中で止まる
pub(super) fn leave_image(ctx: &mut Ctx<'_, '_, Gdiplus>, image: Image) -> Result<(), End> {
    sheet::leave_sheet(ctx, image.sheet)
}

/// パレットを読むのに要る大きさ (バイト)。
///
/// # 契約
/// - 後: 印と数の 8 バイトと、一つにつき 4 バイトの色。色が無くても一つ分を足す @test(sake::guests gdipbmp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色の数を数えるだけ
fn palette_size(palette: &Palette) -> usize {
    palette.colors.len().max(1).saturating_mul(4).saturating_add(8)
}

/// 絵 `image` についての 32 ビットの答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: 絵か `out` が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va), fn(&Sheet) -> u32) -> Result<Reply, End>)]
fn tell_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (image, out): (u32, Va), ask: fn(&Sheet) -> u32) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let word = match sheet::held_sheet(ctx, api, image)? {
        Ok(sheet) => ask(sheet),
        Err(status) => return Ok(status.reply()),
    };
    Ok(ctx.write_or_raise(out, &word.to_le_bytes())?.err().unwrap_or(Status::Ok.reply()))
}

/// `GdipCloneImage(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_for_output`] と [`objects::give_object`] の拒むもの
/// - 後: 絵か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ画素を分け合う絵のポインタを書いて Ok。貸し出している絵の写しも、同じ貸し出しを分け合う @test(sake::guests gdipbmp::the_default_host_matches_windows) @test(sake::guests gdipshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
fn clone_image(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneImage";
    match objects::held_for_output::<Image>(ctx, API, image.0, out)? {
        Ok(image) => {
            sheet::share_sheet(ctx, image.sheet)?;
            objects::give_object(ctx, API, image, out)
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipCreateBitmapFromScan0(幅, 高さ, 行の幅, 色の並び, 画素, 出力先)`。
///
/// # 契約
/// - 拒む: 画素があって幅か高さが負なら `NegativeSize`、[`sheet::fresh_plane`] と [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL か、画素があって行の幅が 0 なら InvalidParameter で出力先に触れない。並びが GDI+ に無いか、画素があって幅か高さが 0 か行の幅が 4 の倍数でないか、画素が無くて [`sheet::fresh_plane`] が作れなければ、NULL を書いて InvalidParameter。他は絵のポインタを書いて Ok で、画素があればそれを使い続け、無ければ全て 0 の画素を確保する @test(sake::guests gdipbmp::the_default_host_matches_windows) @test(sake::guests gdipshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Extent, Extent, DataLength, Number, Va, Va)) -> Result<Reply, End>)]
fn create_bitmap(ctx: &mut Ctx<'_, '_, Gdiplus>, (width, height, stride, code, scan0, out): (Extent, Extent, DataLength, Number, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateBitmapFromScan0";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    let owned = scan0.get() == 0;
    if !owned && stride.0 == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let Some(format) = PixelFormat::of(code.0) else { return objects::give_nothing(ctx, Status::InvalidParameter, out) };
    let plane = if owned {
        sheet::fresh_plane(ctx, format, (width.0, height.0))?
    } else if width.0 == 0 || height.0 == 0 || stride.0 % 4 != 0 {
        None
    } else if width.0.cast_signed() < 0 || height.0.cast_signed() < 0 {
        return Err(unsupported(API, GdiplusCase::NegativeSize));
    } else {
        Some(Plane { format, width: width.0, height: height.0, stride: stride.0, scan0: scan0.get() })
    };
    let Some(plane) = plane else { return objects::give_nothing(ctx, Status::InvalidParameter, out) };
    let sheet = sheet::add_sheet(ctx, API, (plane, Palette::of(format), owned))?;
    objects::give_object(ctx, API, Image { sheet }, out)
}

/// `GdipDisposeImage(絵)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`sheet::leave_sheet`] の拒むもの
/// - 後: 絵が NULL なら InvalidParameter、他は消して Ok。貸し出していてもよい @test(sake::guests gdipbmp::the_default_host_matches_windows) @test(sake::guests gdipshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを返す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage,)) -> Result<Reply, End>)]
fn dispose_image(ctx: &mut Ctx<'_, '_, Gdiplus>, (image,): (GpImage,)) -> Result<Reply, End> {
    const API: &str = "GdipDisposeImage";
    let sheet = match objects::held_object::<Image>(ctx, API, image.0)? {
        Ok(image) => image.sheet,
        Err(status) => return Ok(status.reply()),
    };
    sheet::leave_sheet(ctx, sheet)?;
    objects::discard_object::<Image>(ctx, API, image.0)
}

/// `GdipGetImageDimension(絵, 幅の出力先, 高さの出力先)`。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: どれかが NULL なら InvalidParameter、他は最も近い REAL に直した幅と高さを書いて Ok @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va, Va)) -> Result<Reply, End>)]
fn get_dimension(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, width, height): (GpImage, Va, Va)) -> Result<Reply, End> {
    if width.get() == 0 || height.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let plane = match sheet::held_sheet(ctx, "GdipGetImageDimension", image.0)? {
        Ok(sheet) => sheet.plane,
        Err(status) => return Ok(status.reply()),
    };
    for (out, side) in [(width, plane.width), (height, plane.height)] {
        if let Err(reply) = ctx.write_or_raise(out, &whole(side).bits().to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Status::Ok.reply())
}

/// `GdipGetImageFlags(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_sheet`] の拒むもの
/// - 後: [`tell_sheet`] の答えで、[`PixelFormat::image_flags`] @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
fn get_flags(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    tell_sheet(ctx, "GdipGetImageFlags", (image.0, out), |sheet| sheet.plane.format.image_flags())
}

/// `GdipGetImageHeight(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_sheet`] の拒むもの
/// - 後: [`tell_sheet`] の答えで、高さ @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
fn get_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    tell_sheet(ctx, "GdipGetImageHeight", (image.0, out), |sheet| sheet.plane.height)
}

/// `GdipGetImagePalette(絵, 出力先, 大きさ)`。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: 絵か出力先が NULL か、大きさ (符号の無い数) が [`palette_size`] より小さければ InvalidParameter で、出力先に触れない。色があれば、大きくても InvalidParameter。他は印・数・色を書いて Ok で、色が無ければ数の 0 だけを書く @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va, DataLength)) -> Result<Reply, End>)]
fn get_palette(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out, size): (GpImage, Va, DataLength)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let palette = match sheet::held_sheet(ctx, "GdipGetImagePalette", image.0)? {
        Ok(sheet) => &sheet.palette,
        Err(status) => return Ok(status.reply()),
    };
    let (room, needed) = (host_len(size.0), palette_size(palette));
    if room < needed || (room > needed && !palette.colors.is_empty()) {
        return Ok(Status::InvalidParameter.reply());
    }
    let Ok(count) = u32::try_from(palette.colors.len()) else { return Err(sheet::lost()) };
    let (at, words) = if count == 0 { (out.wrapping_add(4), vec![0]) } else { (out, [palette.flags, count].into_iter().chain(palette.colors.iter().copied()).collect()) };
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    Ok(ctx.write_or_raise(at, &bytes)?.err().unwrap_or(Status::Ok.reply()))
}

/// `GdipGetImagePaletteSize(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: 絵か出力先が NULL なら InvalidParameter、他は [`palette_size`] を書いて Ok @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
fn get_palette_size(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetImagePaletteSize";
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let size = match sheet::held_sheet(ctx, API, image.0)? {
        Ok(sheet) => palette_size(&sheet.palette),
        Err(status) => return Ok(status.reply()),
    };
    let Ok(size) = u32::try_from(size) else { return Err(sheet::lost()) };
    Ok(ctx.write_or_raise(out, &size.to_le_bytes())?.err().unwrap_or(Status::Ok.reply()))
}

/// `GdipGetImagePixelFormat(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_sheet`] の拒むもの
/// - 後: [`tell_sheet`] の答えで、色の並びの番号 @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
fn get_format(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    tell_sheet(ctx, "GdipGetImagePixelFormat", (image.0, out), |sheet| sheet.plane.format.code())
}

/// `GdipGetImageType(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_sheet`] の拒むもの
/// - 後: [`tell_sheet`] の答えで、1 (ImageTypeBitmap) @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
fn get_type(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    tell_sheet(ctx, "GdipGetImageType", (image.0, out), |_| BITMAP)
}

/// `GdipGetImageWidth(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_sheet`] の拒むもの
/// - 後: [`tell_sheet`] の答えで、幅 @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
fn get_width(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    tell_sheet(ctx, "GdipGetImageWidth", (image.0, out), |sheet| sheet.plane.width)
}

/// `GdipSetImagePalette(絵, パレット)`。
///
/// # 契約
/// - 拒む: [`sheet::sole_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: 絵かパレットが NULL か、色の数が 1 から 256 でなければ InvalidParameter。他は [`sheet::sole_sheet`] で画素を分け、色の並びと色の数を照らさず、貸し出していても替えて Ok @test(sake::guests gdipbmp::the_default_host_matches_windows) @test(sake::guests gdipshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
fn set_palette(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, palette): (GpImage, Va)) -> Result<Reply, End> {
    const API: &str = "GdipSetImagePalette";
    if image.0 == 0 || palette.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let [flags, count] = match ctx.read_or_raise::<[u32; 2]>(palette)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if !(1..=MOST_COLORS).contains(&count) {
        return Ok(Status::InvalidParameter.reply());
    }
    let colors = match objects::read_rows::<1>(ctx, API, (palette.wrapping_add(8), host_len(count)))? {
        Ok(rows) => rows.as_flattened().to_vec(),
        Err(reply) => return Ok(reply),
    };
    let key = match sheet::sole_sheet(ctx, API, image.0)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    sheet::sheet_mut(ctx, key)?.palette = Palette { flags, colors };
    Ok(Status::Ok.reply())
}
