//! GDI+ の絵 (GpImage・GpBitmap) を作る関数と、その値を読む関数。確保に失敗したときの他は、どの関数も最後のエラーを変えない
//! (guest/gdipbmp.golden)。

pub(crate) mod codecs;
pub(crate) mod file;
pub(crate) mod load;
pub(crate) mod save;
pub(super) mod lock;
pub(super) mod pixel;
pub(super) mod resource;
pub(super) mod sheet;
pub(super) mod section;

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use crate::Gdiplus;


use sake::win::step::Guest;
use sake_gdiplus_core::image::rotate;
use sake_gdiplus_core::image::{area, calls, create, frames, pixel as image_pixel, raw};


/// 絵の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, images, graphics) = gdiplus.objects.image_shelf();
    calls::State { running, pixels: &mut gdiplus.pixels, made, images, graphics, sheets: &mut gdiplus.sheets, guest: Guest::new(env, process) }
}

/// 絵の関数。
pub static APIS: [Api; 29] = [
    api!(Gdiplus, "GdipBitmapSetResolution", pure(view) calls::set_resolution),
    api!(Gdiplus, "GdipCloneBitmapArea", step(view) area::CloneArea),
    api!(Gdiplus, "GdipCloneBitmapAreaI", step(view) area::CloneAreaI),
    api!(Gdiplus, "GdipCloneImage", pure(view) calls::clone_image),
    api!(Gdiplus, "GdipCreateBitmapFromGdiDib", pure(view) create::create_from_gdi_dib),
    api!(Gdiplus, "GdipCreateBitmapFromScan0", step(view) create::Create),
    api!(Gdiplus, "GdipDisposeImage", step(view) create::Dispose),
    api!(Gdiplus, "GdipGetImageBounds", pure(view) raw::get_image_bounds),
    api!(Gdiplus, "GdipGetImageDimension", pure(view) calls::get_image_dimension),
    api!(Gdiplus, "GdipGetImageFlags", pure(view) calls::get_image_flags),
    api!(Gdiplus, "GdipGetImageHeight", pure(view) calls::get_image_height),
    api!(Gdiplus, "GdipGetImageHorizontalResolution", pure(view) calls::get_horizontal_resolution),
    api!(Gdiplus, "GdipGetImageRawFormat", pure(view) raw::get_raw_format),
    api!(Gdiplus, "GdipGetImagePalette", pure(view) calls::get_image_palette),
    api!(Gdiplus, "GdipGetImagePaletteSize", pure(view) calls::get_image_palette_size),
    api!(Gdiplus, "GdipGetImagePixelFormat", pure(view) calls::get_image_pixel_format),
    api!(Gdiplus, "GdipGetImageType", pure(view) calls::get_image_type),
    api!(Gdiplus, "GdipGetImageVerticalResolution", pure(view) calls::get_vertical_resolution),
    api!(Gdiplus, "GdipGetImageWidth", pure(view) calls::get_image_width),
    api!(Gdiplus, "GdipGetPropertyCount", pure(view) frames::property_count),
    api!(Gdiplus, "GdipGetPropertyIdList", pure(view) frames::property_ids),
    api!(Gdiplus, "GdipGetPropertyItem", narrow pure(view) frames::property_item),
    api!(Gdiplus, "GdipGetPropertyItemSize", narrow pure(view) frames::property_size),
    api!(Gdiplus, "GdipImageGetFrameCount", pure(view) frames::frame_count),
    api!(Gdiplus, "GdipImageGetFrameDimensionsCount", pure(view) frames::dimension_count),
    api!(Gdiplus, "GdipImageGetFrameDimensionsList", pure(view) frames::dimension_list),
    api!(Gdiplus, "GdipImageSelectActiveFrame", step(view) frames::SelectFrame),
    api!(Gdiplus, "GdipImageRotateFlip", step(view) rotate::RotateFlip),
    api!(Gdiplus, "GdipSetImagePalette", step(view) image_pixel::SetPalette),
];

pub(crate) use sake_gdiplus_rules::brush::Image;
