//! DXGI の面へ直に描く描画先 (ID2D1Factory::CreateDxgiSurfaceRenderTarget) と文脈 (D2D1CreateDeviceContext)。
//!
//! どちらも、面の装置を元にした装置と、面のビットマップを描く先にした装置の文脈を一度に作る。装置とビットマップは文脈だけが持つ
//! (guest/d2dstraight.golden の factory.refs・surface.refs・device.refs)。

use super::D2d1;
use super::cases::D2d1Case;
use super::device::{Device, turned_down};
use super::factory::{DPI, E_INVALIDARG, factory, reals, refuse};
use super::form::{self, BGRA, Format, RGBA};
use super::needs::{self, Surface};
use super::object::{Object, Thing, create, given, release};
use super::surface::{INVALID_TARGET, SURFACE_REFS, Shared};
use super::target::{Place, Target, render_properties};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use crate::dxgi::object::Id;
use sake_d2d1_core::straight::{BGRX, Described, judge};
use sake_d2d1_core::surface;
use sake::win::ole32::com::S_OK;
use sake_vector::real::Real;

/// 文脈を作る関数。
pub static APIS: [Api; 1] = [
    api!(D2d1, "D2D1CreateDeviceContext", create_context_alone, loads Unmeasured),
];

/// 面 `found` の装置 `source` を元にした装置の、工場 `maker` の文脈を作る。`shown` があれば、その形式・選択肢・点の数の面のビットマップを
/// 描く先にする。無ければ描く先の無い文脈で、D2DERR_INVALID_TARGET を覚える。
///
/// # 契約
/// - 拒む: 区画を作れないか、参照の数があふれれば `End`
/// - 後: 文脈のポインタ。装置とビットマップは文脈だけが持つ @test(sake::guests d2dstraight::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Id, Surface, Option<(Format, u32)>, [Real; _]) -> Result<u32, End>)]
fn build(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, maker: u32, source: Id, found: Surface, shown: Option<(Format, u32)>, dots: [Real; 2]) -> Result<u32, End> {
    needs::keep_reference(ctx, source)?;
    let device = create(ctx, api, Object::Device(Device::new(maker, Some(source))))?;
    let (bitmap, place, pixels, format) = match shown {
        Some((format, options)) => {
            for _ in 0..SURFACE_REFS {
                needs::keep_reference(ctx, found.id)?;
            }
            let held = Shared { surface: found.id, pixels: found.pixels, format, dots, options };
            let bitmap = create(ctx, api, Object::Owned(device, Thing::Shared(held)))?;
            (Some(bitmap), Place::Bound(bitmap), found.pixels, format)
        }
        None => (None, Place::Context, [0, 0], Format { code: 0, alpha: 0 }),
    };
    let mut target = Target::new(maker, place, (pixels, format), dots);
    if bitmap.is_none() {
        target.record(INVALID_TARGET);
    }
    let addr = create(ctx, api, Object::Owned(device, Thing::Target(Box::new(target))))?;
    if let Some(bitmap) = bitmap {
        release(ctx, (ComObject(bitmap),))?;
    }
    release(ctx, (ComObject(device),))?;
    Ok(addr)
}

/// 面 `surface` の装置と資源。
///
/// # 契約
/// - 拒む: [`needs::surface`] の断る面なら `End`
/// - 後: 装置と資源。BGRA の旗の無い装置の面は `out` に NULL を書いた E_INVALIDARG の答え @test(sake::guests d2dstraight::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, ComObject, Va) -> Result<Result<(Id, Surface), Reply>, End>)]
fn opened(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, surface: ComObject, out: Va) -> Result<Result<(Id, Surface), Reply>, End> {
    let Some(source) = needs::surface_source(ctx, api, surface)? else {
        return refuse(ctx, api, out, E_INVALIDARG).map(Err);
    };
    Ok(Ok((source, needs::surface(ctx, api, surface, Some(source))?)))
}

/// ID2D1Factory::CreateDxgiSurfaceRenderTarget。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の面か記述か出力先か、測っていない面か記述なら `End`
/// - 後: 面を描く先にした文脈を作って S_OK。BGRA の旗の無い装置の面は E_INVALIDARG、他の作れない組は [`judge`] の答えで、どれも NULL を書く @test(sake::guests d2dstraight::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_surface_target(ctx: &mut Ctx<'_, '_, D2d1>, (this, surface, properties, out): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateDxgiSurfaceRenderTarget";
    factory(ctx.dll(), API, this.0)?;
    given(API, &[Va::new(surface.0), properties, out])?;
    let (source, found) = match opened(ctx, API, surface, out)? {
        Ok(made) => made,
        Err(refused) => return Ok(refused),
    };
    let [kind, code, alpha, across, down, usage, level] = match render_properties(ctx, properties)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    let dots = form::dots(reals([across, down]), [DPI; 2]);
    let wanted = Described { kind, code, alpha, usage, level };
    let (format, dots) = match judge(wanted, dots, found.format, found.bind).map_err(|case| unsupported(API, D2d1Case::from(case)))? {
        Ok(made) => made,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    let options = match surface::judge(found.format, found.bind, None).map_err(|case| unsupported(API, D2d1Case::from(case)))? {
        Ok((_, options)) => options,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    let addr = build(ctx, API, this.0, source, found, Some((format, options)), dots)?;
    Ok(ctx.write_or_raise(out, &addr.to_le_bytes())?.err().unwrap_or(Reply::Return(S_OK)))
}

/// `HRESULT D2D1CreateDeviceContext(IDXGISurface *surface, const D2D1_CREATION_PROPERTIES *properties, ID2D1DeviceContext **context)`。
///
/// # 契約
/// - 拒む: NULL の面か出力先か、測っていない面なら `End`
/// - 後: 新しい工場の装置の、面を描く先にした文脈を作って S_OK。描く先にできない面の文脈は描く先が無い。知らない記述と、BGRA の旗の無い装置の面は
///   E_INVALIDARG、面の形式が描けない形式なら WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT で、どれも NULL を書く @test(sake::guests d2dstraight::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn create_context_alone(ctx: &mut Ctx<'_, '_, D2d1>, (surface, properties, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "D2D1CreateDeviceContext";
    given(API, &[Va::new(surface.0), out])?;
    if let Some(reply) = turned_down(ctx, API, properties, out)? {
        return Ok(reply);
    }
    let (source, found) = match opened(ctx, API, surface, out)? {
        Ok(made) => made,
        Err(refused) => return Ok(refused),
    };
    if !matches!(found.format, BGRA | RGBA | BGRX) {
        return Err(unsupported(API, D2d1Case::UnmeasuredFormat));
    }
    let shown = match surface::judge(found.format, found.bind, None).map_err(|case| unsupported(API, D2d1Case::from(case)))? {
        Ok((format, options)) => (options != 0).then_some((format, options)),
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    let maker = create(ctx, API, Object::Factory)?;
    let addr = build(ctx, API, maker, source, found, shown, [DPI; 2])?;
    release(ctx, (ComObject(maker),))?;
    Ok(ctx.write_or_raise(out, &addr.to_le_bytes())?.err().unwrap_or(Reply::Return(S_OK)))
}
