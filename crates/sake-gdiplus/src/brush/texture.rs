//! GDI+ の絵の筆 (GpTexture) の 15 個の関数。
//!
//! 筆は、不透明度を掛けた 32 ビットの色に直した絵の写しを持つ。写しを確保できないときの他は、どの関数も最後のエラーを変えない (guest/gdiptex.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Coord, EnumNumber, Extent, GpAttributes, GpBrush, GpImage};
use sake::win::ctx::Ctx;
use sake_gdiplus_core::brush::calls;
use sake_vector::real::Real;

use crate::Gdiplus;
use crate::brush::{Brush, view};
use crate::cases::GdiplusCase;
use crate::image::part::cut_image;
use crate::image::share_image;
use crate::matrix::Matrix;
use crate::objects;
use crate::status::{Answer, Status};

pub(crate) use sake_gdiplus_rules::brush::Texture;

/// 絵の筆の関数。
pub static APIS: [Api; 15] = [
    api!(Gdiplus, "GdipCreateTexture", create_texture),
    api!(Gdiplus, "GdipCreateTexture2", create_texture_part),
    api!(Gdiplus, "GdipCreateTexture2I", create_texture_part_i),
    api!(Gdiplus, "GdipCreateTextureIA", create_texture_ia),
    api!(Gdiplus, "GdipCreateTextureIAI", create_texture_ia_i),
    api!(Gdiplus, "GdipGetTextureImage", get_texture_image),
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

/// 塗り方の番号の最小 (WrapModeTile)。
const TILE: u32 = 0;
/// 塗り方の番号の最大 (WrapModeClamp)。
const CLAMP: u32 = 4;

/// 絵 `image` の長方形 `area` (無ければ全体) を塗り方 `wrap` で並べる筆を作り、ポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`cut_image`] と [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、絵か出力先が NULL なら InvalidParameter で出力先に触れない。塗り方が 4 より大きいか [`cut_image`] が拒めば NULL を書いて OutOfMemory、他は筆のポインタを書いて Ok @test(sake::guests gdiptex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Option<[u32; 4]>), (u32, Va)) -> Result<Reply, End>)]
fn give_texture(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (image, area): (u32, Option<[u32; 4]>), (wrap, out): (u32, Va)) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if image == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    if wrap > CLAMP {
        return objects::give_nothing(ctx, Status::OutOfMemory, out);
    }
    match cut_image(ctx, api, (image, area))? {
        Ok(Some(image)) => objects::give_object(ctx, api, Brush::Texture(Texture { image, wrap, matrix: Matrix::IDENTITY }), out),
        Ok(None) => objects::give_nothing(ctx, Status::OutOfMemory, out),
        Err(reply) => Ok(reply),
    }
}

/// 絵の属性 `attributes` を通した絵 `image` の長方形 `area` を並べる筆を作り、ポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: 属性が NULL でなければ `TextureAttributes`、[`give_texture`] の拒むもの
/// - 後: 塗り方が 0 (WrapModeTile) の [`give_texture`] の答え @test(sake::guests gdiptex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, u32), ([u32; 4], Va)) -> Result<Reply, End>)]
fn give_plain(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (image, attributes): (u32, u32), (area, out): ([u32; 4], Va)) -> Result<Reply, End> {
    if attributes != 0 {
        return Err(unsupported(api, GdiplusCase::TextureAttributes));
    }
    give_texture(ctx, api, (image, Some(area)), (TILE, out))
}

/// `GdipCreateTexture(絵, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_texture`] の拒むもの
/// - 後: [`give_texture`] の答えで、絵の全体の筆 @test(sake::guests gdiptex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_texture(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, wrap, out): (GpImage, EnumNumber, Va)) -> Result<Reply, End> {
    give_texture(ctx, "GdipCreateTexture", (image.0, None), (wrap.0, out))
}

/// `GdipCreateTexture2(絵, 塗り方, 左, 上, 幅, 高さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_texture`] の拒むもの
/// - 後: [`give_texture`] の答えで、どの値も [`Real::to_int`] で整数に丸めた長方形の筆 @test(sake::guests gdiptex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, EnumNumber, Real, Real, Real, Real, Va)) -> Result<Reply, End>)]
fn create_texture_part(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, wrap, x, y, width, height, out): (GpImage, EnumNumber, Real, Real, Real, Real, Va)) -> Result<Reply, End> {
    give_texture(ctx, "GdipCreateTexture2", (image.0, Some([x, y, width, height].map(Real::to_int))), (wrap.0, out))
}

/// `GdipCreateTexture2I(絵, 塗り方, 左, 上, 幅, 高さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_texture`] の拒むもの
/// - 後: [`give_texture`] の答えで、長方形の筆 @test(sake::guests gdiptex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, EnumNumber, Coord, Coord, Extent, Extent, Va)) -> Result<Reply, End>)]
fn create_texture_part_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, wrap, x, y, width, height, out): (GpImage, EnumNumber, Coord, Coord, Extent, Extent, Va)) -> Result<Reply, End> {
    give_texture(ctx, "GdipCreateTexture2I", (image.0, Some([x.0, y.0, width.0, height.0].map(i32::cast_unsigned))), (wrap.0, out))
}

/// `GdipCreateTextureIA(絵, 絵の属性, 左, 上, 幅, 高さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_plain`] の拒むもの
/// - 後: [`give_plain`] の答えで、どの値も [`Real::to_int`] で整数に丸めた長方形の筆 @test(sake::guests gdiptex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, GpAttributes, Real, Real, Real, Real, Va)) -> Result<Reply, End>)]
fn create_texture_ia(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, attributes, x, y, width, height, out): (GpImage, GpAttributes, Real, Real, Real, Real, Va)) -> Result<Reply, End> {
    give_plain(ctx, "GdipCreateTextureIA", (image.0, attributes.0), ([x, y, width, height].map(Real::to_int), out))
}

/// `GdipCreateTextureIAI(絵, 絵の属性, 左, 上, 幅, 高さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_plain`] の拒むもの
/// - 後: [`give_plain`] の答えで、長方形の筆 @test(sake::guests gdiptex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, GpAttributes, Coord, Coord, Extent, Extent, Va)) -> Result<Reply, End>)]
fn create_texture_ia_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, attributes, x, y, width, height, out): (GpImage, GpAttributes, Coord, Coord, Extent, Extent, Va)) -> Result<Reply, End> {
    give_plain(ctx, "GdipCreateTextureIAI", (image.0, attributes.0), ([x.0, y.0, width.0, height.0].map(i32::cast_unsigned), out))
}

/// `GdipGetTextureImage(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`share_image`] と [`objects::give_object`] の拒むもの
/// - 後: 筆か出力先が NULL なら InvalidParameter で出力先に触れない。他は筆の絵の写しのポインタを書いて Ok。写しを変えても筆は変わらない @test(sake::guests gdiptex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_texture_image(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetTextureImage";
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match objects::held_object::<Brush>(ctx, API, brush.0)? {
        Ok(Brush::Texture(texture)) => {
            share_image(ctx, texture.image)?;
            objects::give_object(ctx, API, texture.image, out)
        }
        Ok(Brush::Solid { .. } | Brush::Hatch { .. } | Brush::Line(_) | Brush::PathGradient(_)) => Err(unsupported(API, GdiplusCase::AnotherBrush)),
        Err(status) => Ok(status.reply()),
    }
}
