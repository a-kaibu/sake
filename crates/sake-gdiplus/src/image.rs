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

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::GpImage;
use sake::win::ctx::Ctx;
use crate::Gdiplus;
use crate::objects;
use crate::status::{Answer, Status};

mod queries;

use sake::win::step::Guest;
use sake_gdiplus_core::image::{calls, create};

use queries::set_palette;

/// 絵の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, images) = gdiplus.objects.image_shelf();
    calls::State { running, pixels: &mut gdiplus.pixels, made, images, sheets: &mut gdiplus.sheets, guest: Guest::new(env, process) }
}

/// 絵の関数。
pub static APIS: [Api; 12] = [
    api!(Gdiplus, "GdipCloneImage", narrow pure(view) calls::clone_image),
    api!(Gdiplus, "GdipCreateBitmapFromScan0", narrow step(view) create::Create),
    api!(Gdiplus, "GdipDisposeImage", narrow step(view) create::Dispose),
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

/// ポインタ `handle` の絵に描けるか。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの
/// - 後: NULL なら InvalidParameter、他は [`PixelFormat::paints`] @test(sake::guests gdipgfx::the_default_host_matches_windows)
pub(super) fn paintable(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<bool, Status>, End> {
    Ok(sheet::held_sheet(ctx, api, handle)?.map(|sheet| sheet.plane.format.paints()))
}
