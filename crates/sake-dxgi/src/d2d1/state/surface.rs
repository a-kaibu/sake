//! 描画先の画素の形式、解像度、大きさの問い合わせ。

use sake_num::{Absent, OrAbsent as _};
use crate::d2d1::D2d1;
use crate::d2d1::factory::{DPI, raw};
use crate::d2d1::form::{self, LARGEST};
use sake_d2d1_core::state::Shape;
use sake_vector::form::Format;
use crate::d2d1::object::given;
use crate::d2d1::target::{Place, change, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;
use super::structure;

/// ID2D1RenderTarget::GetPixelFormat。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 形式と透けの扱いを書いて、書いた番地 @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_pixel_format(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetPixelFormat";
    let format = target(ctx.dll(), API, this.0)?.format;
    structure(ctx, API, out, &[format.code, format.alpha])
}

/// ID2D1RenderTarget::SetDpi。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: どちらも 0 なら 96、どちらも正なら渡した一インチの点の数を持ち、他は変えない @kani(d2d_dots) @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_dpi(ctx: &mut Ctx<'_, '_, D2d1>, (this, across, down): (ComObject, Real, Real)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetDpi";
    let target = change(ctx, API, this.0)?;
    target.dots = form::dots([across, down], [DPI; 2]).absent(Absent::OutOfRange, target.dots);
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetDpi。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 横と縦の一インチの点の数を書く @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_dpi(ctx: &mut Ctx<'_, '_, D2d1>, (this, across, down): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetDpi";
    let dots = target(ctx.dll(), API, this.0)?.dots;
    write_dots(ctx, API, [across, down], dots)
}

/// 一インチの点の数 `dots` (横、縦) を、二つの出力先 `outs` に書く。
///
/// # 契約
/// - 拒む: NULL の番地なら `NullPointer`
/// - 後: 書ければ戻り、触れられなければ access violation @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, [Va; 2], [Real; 2]) -> Result<Reply, End>)]
pub(in crate::d2d1) fn write_dots(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, outs: [Va; 2], dots: [Real; 2]) -> Result<Reply, End> {
    given(api, &outs)?;
    for (out, dots) in outs.into_iter().zip(dots) {
        if let Err(raised) = ctx.write_or_raise(out, &dots.bits().to_le_bytes())? {
            return Ok(raised);
        }
    }
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetSize。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 1/96 インチの幅と高さを書いて、書いた番地 @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_size(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetSize";
    let held = target(ctx.dll(), API, this.0)?;
    let ([width, height], [across, down]) = (held.pixels, held.dots);
    let size = raw([form::dips(width, across), form::dips(height, down)]);
    structure(ctx, API, out, &size)
}

/// ID2D1RenderTarget::GetPixelSize。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 画素の幅と高さを書いて、書いた番地 @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_pixel_size(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetPixelSize";
    let pixels = target(ctx.dll(), API, this.0)?.pixels;
    structure(ctx, API, out, &pixels)
}

/// ID2D1RenderTarget::GetMaximumBitmapSize。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 8388608 @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_maximum_bitmap_size(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetMaximumBitmapSize";
    target(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(LARGEST))
}

/// ID2D1RenderTarget::IsSupported。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の記述か、合わせた描画先か、使い方か機能の度合いを頼む記述なら `End`
/// - 後: [`Shape::supports`] なら 1、他は 0 @kani(d2d_supported_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn is_supported(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::IsSupported";
    given(API, &[properties])?;
    let held = target(ctx.dll(), API, this.0)?;
    let (Place::Window { kind, .. } | Place::Dc { kind, .. }) = held.place else { return Err(unsupported(API, D2d1Case::UnmeasuredSupport)) };
    let held = Shape { kind, format: held.format };
    match ctx.read_or_raise::<[u32; 7]>(properties)? {
        Ok([kind, code, alpha, _, _, 0, 0]) => Ok(Reply::Return(u32::from(held.supports(Shape { kind, format: Format { code, alpha } })))),
        Ok(_) => Err(unsupported(API, D2d1Case::UnmeasuredSupport)),
        Err(raised) => Ok(raised),
    }
}
