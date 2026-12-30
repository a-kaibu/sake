//! 族の集まり (GpFontCollection) にファイルの書体を加える関数の表の行。処理は [`sake_gdiplus_core::font::file`]。

use sake::win::api::{Api, api};
use sake_gdiplus_core::font::file::AddFontFile;

use crate::font::collection::view;

/// 書体を加える関数。
pub static APIS: [Api; 1] = [api!(Gdiplus, "GdipPrivateAddFontFile", narrow step(view) AddFontFile)];
