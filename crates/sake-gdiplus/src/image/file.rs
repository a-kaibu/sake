//! ファイルから絵を読む関数の表の行。処理は [`sake_gdiplus_core::image::file`]。

use sake::win::api::{Api, api};
use sake_gdiplus_core::image::file::{CreateBitmapFile, LoadImageFile};

use crate::image::view;

/// ファイルから絵を読む関数。
pub static APIS: [Api; 4] = [
    api!(Gdiplus, "GdipLoadImageFromFile", narrow step(view) LoadImageFile),
    api!(Gdiplus, "GdipLoadImageFromFileICM", narrow step(view) LoadImageFile),
    api!(Gdiplus, "GdipCreateBitmapFromFile", narrow step(view) CreateBitmapFile),
    api!(Gdiplus, "GdipCreateBitmapFromFileICM", narrow step(view) CreateBitmapFile),
];
