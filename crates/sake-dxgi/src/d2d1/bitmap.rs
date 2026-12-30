//! ビットマップ (ID2D1Bitmap) の作り方と、読む方法、写す方法 (guest/d2dbitmap.golden と、guest/d2dpaint.golden の bitmap.changed・child.* の行)。

use sake_d2d1_core::surface::CANNOT_DRAW;
use sake_d2d1_core::bitmaps::{Held, copy, fill_rows};
use sake_d2d1_core::places::per_dip;
use sake_save::Save;
use super::D2d1;
use super::factory::{E_INVALIDARG, reals, refuse};
use super::form::{self, LARGEST};
use super::image::{Area, Image};
use super::object::{Object, Thing, given, owned, stranger};
use super::target::{RECREATE_TARGET, keep, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::step::{Guest, halted};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, Span};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;

pub(super) mod view;

/// D2DERR_RENDER_TARGET_HAS_LAYER_OR_CLIPRECT。
const CLIPPED: u32 = 0x8899_0017;

/// ビットマップ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Bitmap {
    /// 画素。
    pub(super) image: Image,
    /// 1/96 インチあたりの画素の数。
    pub(super) scale: [Real; 2],
    /// 横と縦の一インチの点の数。
    pub(super) dots: [Real; 2],
    /// 装置の文脈で作ったビットマップの D2D1_BITMAP_OPTIONS。他の作り方は測っていないので `None`。
    pub(super) options: Option<u32>,
}

impl Bitmap {
    /// 画素 `image` を持ち、一インチの点の数が `dots` のビットマップ。
    pub(super) fn plain(image: Image, dots: [Real; 2]) -> Bitmap {
        Bitmap { image, scale: per_dip(dots), dots, options: None }
    }
}

/// 方法 `api` を呼んだビットマップ `this`。
pub(super) fn bitmap<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<&'c Bitmap, End> {
    held_bitmap(dll, this).map_err(|case| unsupported(api, case))
}

/// ビットマップ `this`。
///
/// # 契約
/// - 拒む: ビットマップでなければ `NotObject`、面のビットマップは `SurfacePixels`
/// - 後: その番地の物 @test(sake::guests d2dbitmap::the_default_host_matches_windows)
fn held_bitmap(dll: &D2d1, this: u32) -> Result<&Bitmap, D2d1Case> {
    match owned(dll, this)?.1 {
        Thing::Bitmap(bitmap) => Ok(bitmap),
        Thing::Shared(_) => Err(D2d1Case::SurfacePixels),
        Thing::Target(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Layer(_) => Err(D2d1Case::NotObject),
    }
}

/// 描く源にするビットマップ `this`。CANNOT_DRAW のビットマップを描いた答えは測っていない。
pub(super) fn source<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<&'c Bitmap, End> {
    drawn_from(dll, this).map_err(|case| unsupported(api, case))
}

/// 描く源にするビットマップ `this`。
///
/// # 契約
/// - 拒む: [`held_bitmap`] の断る物と、CANNOT_DRAW のビットマップ (`UnmeasuredOptions`)
/// - 後: その番地の物 @test(sake::guests d2dbitmap::the_default_host_matches_windows)
pub(super) fn drawn_from(dll: &D2d1, this: u32) -> Result<&Bitmap, D2d1Case> {
    let held = held_bitmap(dll, this)?;
    if held.options.is_some_and(|options| options & CANNOT_DRAW != 0) {
        return Err(D2d1Case::UnmeasuredOptions);
    }
    Ok(held)
}

/// ビットマップ `this` を変えるために借りる。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<&mut Bitmap, End>)]
pub(super) fn change<'c>(ctx: &'c mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<&'c mut Bitmap, End> {
    match ctx.dll_mut().objects.kind_mut(this) {
        Some(Object::Owned(_, Thing::Bitmap(bitmap))) => Ok(bitmap),
        Some(Object::Owned(_, Thing::Shared(_))) => Err(unsupported(api, D2d1Case::SurfacePixels)),
        _ => Err(stranger(api)),
    }
}

/// ID2D1RenderTarget::CreateBitmap。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の記述か出力先か、測っていない形式か、画素を持てない大きさなら `End`
/// - 後: ビットマップを作り、元の画素があれば写して S_OK。点の数がどちらも 0 なら描画先の点の数。点の数の誤り、形式の誤り ([`form::bitmap_format`])、元の画素があるのに一行のバイト数が 0 か大き過ぎる誤り (E_INVALIDARG) の順に調べ、誤りなら NULL を書く @kani(d2d_bitmap_formats) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Span, Span, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, width, height, from, pitch, properties, out): (ComObject, Span, Span, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateBitmap";
    let default = target(ctx.dll(), API, this.0)?.dots;
    given(API, &[properties, out])?;
    let [code, alpha, across, down] = match ctx.read_or_raise::<[u32; 4]>(properties)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    let pixels = [width.0, height.0];
    let Some(dots) = form::dots(reals([across, down]), default) else {
        return refuse(ctx, API, out, E_INVALIDARG);
    };
    let format = match form::bitmap_format(pixels, form::Requested { code, alpha }).map_err(|case| unsupported(API, D2d1Case::from(case)))? {
        Ok(format) => format,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    if (from.get() != 0 && pitch.0 == 0) || pixels.iter().any(|side| *side > LARGEST) {
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    let mut image = Image::new(pixels, format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
    if from.get() != 0 {
        let (process, at) = (ctx.process(), ctx.at());
        if let Err(halt) = fill_rows(&mut Guest::new(ctx.env(), process), &mut image, Area::whole(pixels.into()), (from, pitch.0)) {
            return halted(API, at, halt);
        }
    }
    keep(ctx, API, this.0, Thing::Bitmap(Bitmap::plain(image, dots)), out)
}

/// ID2D1Bitmap::CopyFromRenderTarget。
///
/// # 契約
/// - 拒む: ビットマップか描画先のポインタでなければ `End`
/// - 後: 描画先の溜めた命令を画素にし、その範囲を写して S_OK。描画先が誤りを覚えていれば、画素にはしてその HRESULT。この一枚の切り抜きを積んでいれば、画素にせずに D2DERR_RENDER_TARGET_HAS_LAYER_OR_CLIPRECT。描く先の無い文脈からは D2DERR_RECREATE_TARGET (誤りとしては覚えない)。形式が違えば E_INVALIDARG @test(sake::guests d2dbitmap::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn copy_from_render_target(ctx: &mut Ctx<'_, '_, D2d1>, (this, point, from, source): (ComObject, Va, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Bitmap::CopyFromRenderTarget";
    bitmap(ctx.dll(), API, this.0)?;
    let scene = &target(ctx.dll(), API, from.0)?.scene;
    let (fault, depth) = (scene.fault(), scene.depth());
    if fault.is_none() && depth != 0 {
        return Ok(Reply::Return(CLIPPED));
    }
    super::draw::settle(ctx, API, from.0)?;
    if let Some(fault) = fault {
        return Ok(Reply::Return(fault.code));
    }
    let Some(drawn) = super::target::target(ctx.dll(), API, from.0)?.place.bitmap() else { return Ok(Reply::Return(RECREATE_TARGET)) };
    let image = bitmap(ctx.dll(), API, drawn)?.image.clone();
    let (process, at) = (ctx.process(), ctx.at());
    let (dll, _, _, env) = ctx.layers();
    match copy(Held { bitmaps: dll, guest: Guest::new(env, process) }, (this, point), &image, source) {
        Ok(answer) => Ok(Reply::Return(answer.value)),
        Err(halt) => halted(API, at, halt),
    }
}
