//! 絵の一つの画素を読み書きする関数の表。処理は [`sake_gdiplus_core::image::pixel`]。

use sake::win::api::{Api, api};
use sake_gdiplus_core::image::pixel as image_pixel;

use crate::image::view;

/// 画素の関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipBitmapGetPixel", narrow pure(view) image_pixel::get_pixel),
    api!(Gdiplus, "GdipBitmapSetPixel", narrow step(view) image_pixel::PutPixel),
];
