//! GDI+ の絵 (GpImage・GpBitmap) を作る関数と、その値を読む関数。確保に失敗したときの他は、どの関数も最後のエラーを変えない
//! (guest/gdipbmp.golden)。

pub(crate) mod codecs;
pub(crate) mod file;
pub(crate) mod load;
pub(super) mod lock;
pub(super) mod part;
pub(super) mod pixel;
pub(super) mod sheet;
pub(super) mod section;
pub(super) mod turn;

use sake_geom::Size;
use sake_gdiplus_rules::pixel::plane::{Given, given};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, Extent, GpImage, Number};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use crate::Gdiplus;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use crate::image::sheet::Plane;
use crate::objects;
use crate::status::{Answer, Status};

mod queries;

use sake::win::step::Guest;
use sake_gdiplus_core::image::calls;

use queries::set_palette;

/// 絵の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let (made, images) = gdiplus.objects.image_shelf();
    calls::State { made, images, sheets: &mut gdiplus.sheets, guest: Guest::new(env, process) }
}

/// 絵の関数。
pub static APIS: [Api; 12] = [
    api!(Gdiplus, "GdipCloneImage", narrow pure(view) calls::clone_image),
    api!(Gdiplus, "GdipCreateBitmapFromScan0", create_bitmap),
    api!(Gdiplus, "GdipDisposeImage", dispose_image),
    api!(Gdiplus, "GdipGetImageDimension", narrow pure(view) calls::get_image_dimension),
    api!(Gdiplus, "GdipGetImageFlags", narrow pure(view) calls::get_image_flags),
    api!(Gdiplus, "GdipGetImageHeight", narrow pure(view) calls::get_image_height),
    api!(Gdiplus, "GdipGetImagePalette", narrow pure(view) calls::get_image_palette),
    api!(Gdiplus, "GdipGetImagePaletteSize", narrow pure(view) calls::get_image_palette_size),
    api!(Gdiplus, "GdipGetImagePixelFormat", narrow pure(view) calls::get_image_pixel_format),
    api!(Gdiplus, "GdipGetImageType", narrow pure(view) calls::get_image_type),
    api!(Gdiplus, "GdipGetImageWidth", narrow pure(view) calls::get_image_width),
    api!(Gdiplus, "GdipSetImagePalette", set_palette),
];

/// パレットの色の数の最大。
const MOST_COLORS: u32 = 256;

pub(crate) use sake_gdiplus_rules::brush::Image;

/// `image` と同じ画素を分け合う絵を一つ増やす。
///
/// # 契約
/// - 拒む: [`sheet::share_sheet`] の拒むもの
/// - 後: 分け合う絵の数が一つ増える @test(sake::guests gdiptex::the_default_host_matches_windows)
pub(super) fn share_image(ctx: &mut Ctx<'_, '_, Gdiplus>, image: Image) -> Result<(), End> {
    sheet::share_sheet(ctx, image.sheet)
}

/// ポインタ `handle` の絵に描けるか。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの
/// - 後: NULL なら InvalidParameter、他は [`PixelFormat::paints`] @test(sake::guests gdipgfx::the_default_host_matches_windows)
pub(super) fn paintable(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<bool, Status>, End> {
    Ok(sheet::held_sheet(ctx, api, handle)?.map(|sheet| sheet.plane.format.paints()))
}

/// `image` を捨てる。
///
/// # 契約
/// - 拒む: [`sheet::leave_sheet`] の拒むもの
/// - 後: 分け合う絵の数が一つ減り、無くなれば画素を返す @test(sake::guests gdiptex::the_default_host_matches_windows)
pub(super) fn leave_image(ctx: &mut Ctx<'_, '_, Gdiplus>, image: Image) -> Result<(), End> {
    sheet::leave_sheet(ctx, image.sheet)
}

/// `GdipCreateBitmapFromScan0(幅, 高さ, 行の幅, 色の並び, 画素, 出力先)`。
///
/// # 契約
/// - 拒む: 画素があって幅か高さが負なら `NegativeSize`、[`sheet::fresh_plane`] と [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL か、画素があって行の幅が 0 なら InvalidParameter で出力先に触れない。並びが GDI+ に無いか、画素があって幅か高さが 0 か行の幅が 4 の倍数でないか、画素が無くて [`sheet::fresh_plane`] が作れなければ、NULL を書いて InvalidParameter。他は絵のポインタを書いて Ok で、画素があればそれを使い続け、無ければ全て 0 の画素を確保する @test(sake::guests gdipbmp::the_default_host_matches_windows) @test(sake::guests gdipshare::the_default_host_matches_windows)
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
        sheet::fresh_plane(ctx, format, (width.0.cast_unsigned(), height.0.cast_unsigned()))?
    } else {
        match given(Size { width: width.0, height: height.0 }, stride.0) {
            Given::Invalid => None,
            Given::Negative => return Err(unsupported(API, GdiplusCase::NegativeSize)),
            Given::Fine => Some(Plane { format, width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), stride: stride.0, scan0: scan0.get() }),
        }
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

