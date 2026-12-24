//! GDI+ の絵の筆 (GpTexture) の 15 個の関数。
//!
//! 筆は、不透明度を掛けた 32 ビットの色に直した絵の写しを持つ。写しを確保できないときの他は、どの関数も最後のエラーを変えない (guest/gdiptex.golden)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{Coord, EnumNumber, Extent, GpAttributes, GpBrush, GpImage, GpMatrix};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::brush::Brush;
use crate::win::gdiplus::brush::kind::{change_kind, held_kind, tell_kind};
use crate::win::gdiplus::brush::turning::{Turning, give_turn, multiply_turn, set_turn, straighten_brush, turn_brush};
use crate::win::gdiplus::image::part::cut_image;
use crate::win::gdiplus::image::{Image, share_image};
use crate::win::gdiplus::matrix::Matrix;
use crate::win::gdiplus::objects;
use crate::win::real::Real;
use crate::win::gdiplus::status::Status;

/// 絵の筆の関数。
pub static APIS: [Api; 15] = [
    api!(Gdiplus, "GdipCreateTexture", typed create_texture),
    api!(Gdiplus, "GdipCreateTexture2", typed create_texture_part),
    api!(Gdiplus, "GdipCreateTexture2I", typed create_texture_part_i),
    api!(Gdiplus, "GdipCreateTextureIA", typed create_texture_ia),
    api!(Gdiplus, "GdipCreateTextureIAI", typed create_texture_ia_i),
    api!(Gdiplus, "GdipGetTextureImage", typed get_texture_image),
    api!(Gdiplus, "GdipGetTextureTransform", typed get_texture_transform),
    api!(Gdiplus, "GdipGetTextureWrapMode", typed get_texture_wrap_mode),
    api!(Gdiplus, "GdipMultiplyTextureTransform", typed multiply_texture_transform),
    api!(Gdiplus, "GdipResetTextureTransform", typed reset_texture_transform),
    api!(Gdiplus, "GdipRotateTextureTransform", typed rotate_texture_transform),
    api!(Gdiplus, "GdipScaleTextureTransform", typed scale_texture_transform),
    api!(Gdiplus, "GdipSetTextureTransform", typed set_texture_transform),
    api!(Gdiplus, "GdipSetTextureWrapMode", typed set_texture_wrap_mode),
    api!(Gdiplus, "GdipTranslateTextureTransform", typed translate_texture_transform),
];

/// 塗り方の番号の最小 (WrapModeTile)。
const TILE: u32 = 0;
/// 塗り方の番号の最大 (WrapModeClamp)。
const CLAMP: u32 = 4;

/// 絵の筆。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct Texture {
    /// 筆の持つ絵。
    pub(in crate::win::gdiplus) image: Image,
    /// 塗り方の番号 (`GpWrapMode`)。
    pub(in crate::win::gdiplus) wrap: u32,
    /// 筆から塗る面への行列。
    pub(in crate::win::gdiplus) matrix: Matrix,
}

impl Turning for Texture {
    fn turned(&mut self) -> &mut Matrix {
        &mut self.matrix
    }
}

/// 絵 `image` の長方形 `area` (無ければ全体) を塗り方 `wrap` で並べる筆を作り、ポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`cut_image`] と [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、絵か出力先が NULL なら InvalidParameter で出力先に触れない。塗り方が 4 より大きいか [`cut_image`] が拒めば NULL を書いて OutOfMemory、他は筆のポインタを書いて Ok @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_texture(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, wrap, out): (GpImage, EnumNumber, Va)) -> Result<Reply, End> {
    give_texture(ctx, "GdipCreateTexture", (image.0, None), (wrap.0, out))
}

/// `GdipCreateTexture2(絵, 塗り方, 左, 上, 幅, 高さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_texture`] の拒むもの
/// - 後: [`give_texture`] の答えで、どの値も [`Real::to_int`] で整数に丸めた長方形の筆 @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, EnumNumber, Real, Real, Real, Real, Va)) -> Result<Reply, End>)]
fn create_texture_part(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, wrap, x, y, width, height, out): (GpImage, EnumNumber, Real, Real, Real, Real, Va)) -> Result<Reply, End> {
    give_texture(ctx, "GdipCreateTexture2", (image.0, Some([x, y, width, height].map(Real::to_int))), (wrap.0, out))
}

/// `GdipCreateTexture2I(絵, 塗り方, 左, 上, 幅, 高さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_texture`] の拒むもの
/// - 後: [`give_texture`] の答えで、長方形の筆 @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, EnumNumber, Coord, Coord, Extent, Extent, Va)) -> Result<Reply, End>)]
fn create_texture_part_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, wrap, x, y, width, height, out): (GpImage, EnumNumber, Coord, Coord, Extent, Extent, Va)) -> Result<Reply, End> {
    give_texture(ctx, "GdipCreateTexture2I", (image.0, Some([x.0, y.0, width.0, height.0])), (wrap.0, out))
}

/// `GdipCreateTextureIA(絵, 絵の属性, 左, 上, 幅, 高さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_plain`] の拒むもの
/// - 後: [`give_plain`] の答えで、どの値も [`Real::to_int`] で整数に丸めた長方形の筆 @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, GpAttributes, Real, Real, Real, Real, Va)) -> Result<Reply, End>)]
fn create_texture_ia(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, attributes, x, y, width, height, out): (GpImage, GpAttributes, Real, Real, Real, Real, Va)) -> Result<Reply, End> {
    give_plain(ctx, "GdipCreateTextureIA", (image.0, attributes.0), ([x, y, width, height].map(Real::to_int), out))
}

/// `GdipCreateTextureIAI(絵, 絵の属性, 左, 上, 幅, 高さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_plain`] の拒むもの
/// - 後: [`give_plain`] の答えで、長方形の筆 @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, GpAttributes, Coord, Coord, Extent, Extent, Va)) -> Result<Reply, End>)]
fn create_texture_ia_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, attributes, x, y, width, height, out): (GpImage, GpAttributes, Coord, Coord, Extent, Extent, Va)) -> Result<Reply, End> {
    give_plain(ctx, "GdipCreateTextureIAI", (image.0, attributes.0), ([x.0, y.0, width.0, height.0], out))
}

/// `GdipGetTextureImage(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`held_kind`] と [`share_image`] と [`objects::give_object`] の拒むもの
/// - 後: 筆か出力先が NULL なら InvalidParameter で出力先に触れない。他は筆の絵の写しのポインタを書いて Ok。写しを変えても筆は変わらない @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_texture_image(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetTextureImage";
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match held_kind::<Texture>(ctx, API, brush.0)? {
        Ok(texture) => {
            share_image(ctx, texture.image)?;
            objects::give_object(ctx, API, texture.image, out)
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipGetTextureTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`give_turn`] の拒むもの
/// - 後: [`give_turn`] の答え @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
fn get_texture_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, handles: (GpBrush, GpMatrix)) -> Result<Reply, End> {
    give_turn::<Texture>(ctx, "GdipGetTextureTransform", handles)
}

/// `GdipGetTextureWrapMode(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、塗り方の番号 @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_texture_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetTextureWrapMode", brush.0, out, |texture: &Texture| [texture.wrap])
}

/// `GdipMultiplyTextureTransform(筆, 行列, 順)`。
///
/// # 契約
/// - 拒む: [`multiply_turn`] の拒むもの
/// - 後: [`multiply_turn`] の答え @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End>)]
fn multiply_texture_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End> {
    multiply_turn::<Texture>(ctx, "GdipMultiplyTextureTransform", args)
}

/// `GdipResetTextureTransform(筆)`。
///
/// # 契約
/// - 拒む: [`straighten_brush`] の拒むもの
/// - 後: [`straighten_brush`] の答え @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush,)) -> Result<Reply, End>)]
fn reset_texture_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush,): (GpBrush,)) -> Result<Reply, End> {
    straighten_brush::<Texture>(ctx, "GdipResetTextureTransform", brush.0)
}

/// `GdipRotateTextureTransform(筆, 角, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、回転を掛ける @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, EnumNumber)) -> Result<Reply, End>)]
fn rotate_texture_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, angle, order): (GpBrush, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<Texture, _>(ctx, "GdipRotateTextureTransform", (brush.0, order.0), |matrix, order| matrix.rotated(angle, order))
}

/// `GdipScaleTextureTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、倍率を掛ける @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End>)]
fn scale_texture_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<Texture, _>(ctx, "GdipScaleTextureTransform", (brush.0, order.0), |matrix, order| matrix.scaled(x, y, order))
}

/// `GdipSetTextureTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`set_turn`] の拒むもの
/// - 後: [`set_turn`] の答えで、筆の行列を渡された行列に替える @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
fn set_texture_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, handles: (GpBrush, GpMatrix)) -> Result<Reply, End> {
    set_turn::<Texture, _>(ctx, "GdipSetTextureTransform", handles, |_, by| *by)
}

/// `GdipSetTextureWrapMode(筆, 塗り方)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: 筆が NULL なら InvalidParameter、他は Ok。塗り方は、4 より大きければ変わらない @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, EnumNumber)) -> Result<Reply, End>)]
fn set_texture_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, wrap): (GpBrush, EnumNumber)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetTextureWrapMode", brush.0, |texture: &mut Texture| {
        if wrap.0 <= CLAMP {
            texture.wrap = wrap.0;
        }
        Ok(())
    })
}

/// `GdipTranslateTextureTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、平行移動を掛ける @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End>)]
fn translate_texture_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<Texture, _>(ctx, "GdipTranslateTextureTransform", (brush.0, order.0), |matrix, order| matrix.translated(x, y, order))
}
