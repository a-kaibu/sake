//! GDI+ の絵の筆 (GpTexture) の 15 個の関数の表。処理は [`sake_gdiplus_core::brush::calls`]。

use sake::win::api::{Api, api};
use sake_gdiplus_core::brush::calls;
use sake_gdiplus_core::brush::calls::{make, sharing};

use crate::brush::{sharing_view, view};

pub(crate) use sake_gdiplus_rules::brush::Texture;

/// 絵の筆の関数。
pub static APIS: [Api; 15] = [
    api!(Gdiplus, "GdipCreateTexture", narrow step(sharing_view) make::CreateTexture),
    api!(Gdiplus, "GdipCreateTexture2", narrow step(sharing_view) make::CreateTexturePart),
    api!(Gdiplus, "GdipCreateTexture2I", narrow step(sharing_view) make::CreateTexturePartI),
    api!(Gdiplus, "GdipCreateTextureIA", narrow step(sharing_view) make::CreateTextureIa),
    api!(Gdiplus, "GdipCreateTextureIAI", narrow step(sharing_view) make::CreateTextureIaI),
    api!(Gdiplus, "GdipGetTextureImage", narrow pure(sharing_view) sharing::get_texture_image),
    api!(Gdiplus, "GdipGetTextureTransform", narrow pure(view) calls::texture::get_texture_transform),
    api!(Gdiplus, "GdipGetTextureWrapMode", narrow pure(view) calls::texture::get_texture_wrap_mode),
    api!(Gdiplus, "GdipMultiplyTextureTransform", narrow pure(view) calls::texture::multiply_texture_transform),
    api!(Gdiplus, "GdipResetTextureTransform", narrow pure(view) calls::texture::reset_texture_transform),
    api!(Gdiplus, "GdipRotateTextureTransform", narrow pure(view) calls::texture::rotate_texture_transform),
    api!(Gdiplus, "GdipScaleTextureTransform", narrow pure(view) calls::texture::scale_texture_transform),
    api!(Gdiplus, "GdipSetTextureTransform", narrow pure(view) calls::texture::set_texture_transform),
    api!(Gdiplus, "GdipSetTextureWrapMode", narrow pure(view) calls::texture::set_texture_wrap_mode),
    api!(Gdiplus, "GdipTranslateTextureTransform", narrow pure(view) calls::texture::translate_texture_transform),
];
