//! 工場が作るジオメトリと線の形。

use sake_d2d1_core::arguments::known_fill;
use crate::d2d1::D2d1;
use crate::d2d1::figure::Outline;
use crate::d2d1::object::{Body, Group, given, made, stranger};
use crate::d2d1::path::Path;
use crate::d2d1::stroke::{Stroke, acceptable};
use sake_vector::stroke::Transformed;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength, EnumNumber};
use sake::win::ctx::Ctx;
use sake_vector::real::Real;
use super::{E_INVALIDARG, WRONG_FACTORY, factory, produce, reals, refuse, words};

/// 番地 `from` の `N` 個の数を持つ図形を作る。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 数をそのまま持つ図形 (NaN や逆さまの長方形も断らない) @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, (ComObject, Va, Va), fn([Real; N]) -> Body) -> Result<Reply, End>)]
fn shape<const N: usize>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, from, out): (ComObject, Va, Va), body: fn([Real; N]) -> Body) -> Result<Reply, End>
where
    [u32; N]: sake::win::abi::Layout,
{
    given(api, &[from, out])?;
    match ctx.read_or_raise::<[u32; N]>(from)? {
        Ok(words) => produce(ctx, api, this.0, body(reals(words)), out),
        Err(raised) => Ok(raised),
    }
}

/// ID2D1Factory::CreateRectangleGeometry。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 長方形を作って S_OK @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_rectangle_geometry(ctx: &mut Ctx<'_, '_, D2d1>, args: (ComObject, Va, Va)) -> Result<Reply, End> {
    shape(ctx, "ID2D1Factory2::CreateRectangleGeometry", args, Body::Rectangle)
}

/// ID2D1Factory::CreateRoundedRectangleGeometry。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 角の丸い長方形を作って S_OK @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_rounded_rectangle_geometry(ctx: &mut Ctx<'_, '_, D2d1>, args: (ComObject, Va, Va)) -> Result<Reply, End> {
    shape(ctx, "ID2D1Factory2::CreateRoundedRectangleGeometry", args, Body::Rounded)
}

/// ID2D1Factory::CreateEllipseGeometry。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 楕円を作って S_OK @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_ellipse_geometry(ctx: &mut Ctx<'_, '_, D2d1>, args: (ComObject, Va, Va)) -> Result<Reply, End> {
    shape(ctx, "ID2D1Factory2::CreateEllipseGeometry", args, Body::Ellipse)
}

/// 図形 `geometry` が工場 `this` の物か。
///
/// # 契約
/// - 拒む: 図形のポインタでなければ `NotObject`
/// - 後: 作った工場が `this` なら `true` @test(sake::guests d2dfact::the_default_host_matches_windows)
fn own(dll: &D2d1, api: &'static str, this: u32, geometry: u32) -> Result<bool, End> {
    let (factory, body) = made(dll, api, geometry)?;
    if body.is_geometry() { Ok(factory == this) } else { Err(stranger(api)) }
}

/// ID2D1Factory::CreateGeometryGroup。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の出力先か、図形でないポインタを並べたなら `End`
/// - 後: 並びの順に図形の参照を一つずつ持つ集まりを作って S_OK (空でもよい)。知らない塗り方は E_INVALIDARG、他の工場の図形があれば D2DERR_WRONG_FACTORY で、NULL を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_geometry_group(ctx: &mut Ctx<'_, '_, D2d1>, (this, mode, list, count, out): (ComObject, EnumNumber, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateGeometryGroup";
    factory(ctx.dll(), API, this.0)?;
    if !known_fill(mode.0) {
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    let sources = match words(ctx, list, count.0)? {
        Ok(sources) => sources,
        Err(raised) => return Ok(raised),
    };
    for source in &sources {
        if !own(ctx.dll(), API, this.0, *source)? {
            return refuse(ctx, API, out, WRONG_FACTORY);
        }
    }
    produce(ctx, API, this.0, Body::Group(Group { mode: mode.0, sources }), out)
}

/// ID2D1Factory::CreateTransformedGeometry。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地か、図形でないポインタなら `End`
/// - 後: 元の図形の参照と行列 (どの値でも) を持つ図形を作って S_OK。他の工場の図形なら D2DERR_WRONG_FACTORY で、NULL を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_transformed_geometry(ctx: &mut Ctx<'_, '_, D2d1>, (this, source, matrix, out): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateTransformedGeometry";
    given(API, &[matrix, out])?;
    let matrix = match ctx.read_or_raise::<[u32; 6]>(matrix)? {
        Ok(words) => reals(words),
        Err(raised) => return Ok(raised),
    };
    if !own(ctx.dll(), API, this.0, source.0)? {
        return refuse(ctx, API, out, WRONG_FACTORY);
    }
    produce(ctx, API, this.0, Body::Transformed(source.0, matrix), out)
}

/// ID2D1Factory::CreatePathGeometry。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の出力先なら `End`
/// - 後: まだ開いていない道を作って S_OK @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_path_geometry(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    produce(ctx, "ID2D1Factory2::CreatePathGeometry", this.0, Body::Path(Path::New, Outline::empty()), out)
}

/// ID2D1Factory::CreateStrokeStyle。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 線の書式を作って S_OK。[`acceptable`] でなければ E_INVALIDARG で、NULL を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_stroke_style(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties, dashes, count, out): (ComObject, Va, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateStrokeStyle";
    given(API, &[properties, out])?;
    let properties = match ctx.read_or_raise::<[u32; 7]>(properties)? {
        Ok(properties) => properties,
        Err(raised) => return Ok(raised),
    };
    if !acceptable(properties, dashes.get() != 0, count.0) {
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    match words(ctx, dashes, if dashes.get() == 0 { 0 } else { count.0 })? {
        Ok(custom) => produce(ctx, API, this.0, Body::Stroke(Stroke::new(properties, custom)), out),
        Err(raised) => Ok(raised),
    }
}

/// ID2D1Factory1::CreateStrokeStyle。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 線の変換の種類を持つ書式を作って S_OK。[`acceptable`] でないか知らない種類なら E_INVALIDARG で、NULL を書く @test(sake::guests d2dfixed::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_stroke_style1(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties, dashes, count, out): (ComObject, Va, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateStrokeStyle1";
    given(API, &[properties, out])?;
    let [start, end, dash, join, miter, style, offset, transform] = match ctx.read_or_raise::<[u32; 8]>(properties)? {
        Ok(properties) => properties,
        Err(raised) => return Ok(raised),
    };
    let properties = [start, end, dash, join, miter, style, offset];
    let Some(transform) = Transformed::of(transform).filter(|_| acceptable(properties, dashes.get() != 0, count.0)) else {
        return refuse(ctx, API, out, E_INVALIDARG);
    };
    match words(ctx, dashes, if dashes.get() == 0 { 0 } else { count.0 })? {
        Ok(custom) => produce(ctx, API, this.0, Body::Stroke(Stroke { transform, ..Stroke::new(properties, custom) }), out),
        Err(raised) => Ok(raised),
    }
}
