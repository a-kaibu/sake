//! 円形グラデーションのブラシの生成と、値の読み書き。塗る色の計算は [`sake_vector::ramp::Ramp::radial`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_save::Save;
use sake_vector::brush::Look;
use sake_vector::real::Real;

use super::{look, stops};
use crate::d2d1::D2d1;
use crate::d2d1::factory::{raw, reals};
use crate::d2d1::object::{Object, Thing, given, hand_over, stranger};
use crate::d2d1::state::structure;
use crate::d2d1::target::{keep, target};

/// 円形グラデーションのブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::d2d1) struct RadialBrush {
    /// 濃さと変換。
    #[save(1)]
    pub(in crate::d2d1) look: Look,
    /// 中心。
    #[save(2)]
    pub(in crate::d2d1) center: [Real; 2],
    /// 中心から原点へのずれ。
    #[save(3)]
    pub(in crate::d2d1) offset: [Real; 2],
    /// 横と縦の半径。
    #[save(4)]
    pub(in crate::d2d1) radius: [Real; 2],
    /// 色の並びのポインタ。
    #[save(5)]
    pub(in crate::d2d1) stops: u32,
}

/// 方法 `api` を呼んだ円形グラデーションのブラシ `this`。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<&mut RadialBrush, End>)]
fn radial<'c>(ctx: &'c mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<&'c mut RadialBrush, End> {
    match ctx.dll_mut().objects.kind_mut(this) {
        Some(Object::Owned(_, Thing::Radial(radial))) => Ok(radial),
        _ => Err(stranger(api)),
    }
}

/// ID2D1RenderTarget::CreateRadialGradientBrush。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、色の並びでないポインタか、NULL の値か出力先なら `End`
/// - 後: 中心と原点のずれと半径と記述の値をそのまま持ち、色の並びの参照を一つ持つブラシを作って S_OK。色の並びが NULL なら access violation @test(sake::guests d2dradial::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_radial_gradient_brush(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties, brush_properties, collection, out): (ComObject, Va, Va, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateRadialGradientBrush";
    target(ctx.dll(), API, this.0)?;
    given(API, &[properties, out])?;
    if collection.0 == 0
        && let Err(raised) = ctx.read_or_raise::<[u32; 1]>(Va::new(0))?
    {
        return Ok(raised);
    }
    stops(ctx.dll(), API, collection.0)?;
    let [x, y, across, down, wide, tall] = match ctx.read_or_raise::<[u32; 6]>(properties)? {
        Ok(words) => reals(words),
        Err(raised) => return Ok(raised),
    };
    match look(ctx, brush_properties)? {
        Ok(look) => {
            let made = RadialBrush { look, center: [x, y], offset: [across, down], radius: [wide, tall], stops: collection.0 };
            keep(ctx, API, this.0, Thing::Radial(made), out)
        }
        Err(raised) => Ok(raised),
    }
}

/// ID2D1RadialGradientBrush::SetCenter。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 中心をそのまま持つ @test(sake::guests d2dradial::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_center(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y): (ComObject, Real, Real)) -> Result<Reply, End> {
    radial(ctx, "ID2D1RadialGradientBrush::SetCenter", this.0)?.center = [x, y];
    Ok(Reply::Return(0))
}

/// ID2D1RadialGradientBrush::SetGradientOriginOffset。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: ずれをそのまま持つ @test(sake::guests d2dradial::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_gradient_origin_offset(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y): (ComObject, Real, Real)) -> Result<Reply, End> {
    radial(ctx, "ID2D1RadialGradientBrush::SetGradientOriginOffset", this.0)?.offset = [x, y];
    Ok(Reply::Return(0))
}

/// ID2D1RadialGradientBrush::SetRadiusX。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 横の半径をそのまま持つ @test(sake::guests d2dradial::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_radius_x(ctx: &mut Ctx<'_, '_, D2d1>, (this, radius): (ComObject, Real)) -> Result<Reply, End> {
    let [wide, _] = &mut radial(ctx, "ID2D1RadialGradientBrush::SetRadiusX", this.0)?.radius;
    *wide = radius;
    Ok(Reply::Return(0))
}

/// ID2D1RadialGradientBrush::SetRadiusY。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 縦の半径をそのまま持つ @test(sake::guests d2dradial::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_radius_y(ctx: &mut Ctx<'_, '_, D2d1>, (this, radius): (ComObject, Real)) -> Result<Reply, End> {
    let [_, tall] = &mut radial(ctx, "ID2D1RadialGradientBrush::SetRadiusY", this.0)?.radius;
    *tall = radius;
    Ok(Reply::Return(0))
}

/// ID2D1RadialGradientBrush::GetCenter。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 中心を書いて、書いた番地 @test(sake::guests d2dradial::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_center(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RadialGradientBrush::GetCenter";
    let point = raw(radial(ctx, API, this.0)?.center);
    structure(ctx, API, out, &point)
}

/// ID2D1RadialGradientBrush::GetGradientOriginOffset。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: ずれを書いて、書いた番地 @test(sake::guests d2dradial::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_gradient_origin_offset(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RadialGradientBrush::GetGradientOriginOffset";
    let point = raw(radial(ctx, API, this.0)?.offset);
    structure(ctx, API, out, &point)
}

/// ID2D1RadialGradientBrush::GetRadiusX。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 横の半径 (ST(0)) @test(sake::guests d2dradial::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_radius_x(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    let [wide, _] = radial(ctx, "ID2D1RadialGradientBrush::GetRadiusX", this.0)?.radius;
    Ok(Reply::ReturnSingle(wide.bits()))
}

/// ID2D1RadialGradientBrush::GetRadiusY。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 縦の半径 (ST(0)) @test(sake::guests d2dradial::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_radius_y(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    let [_, tall] = radial(ctx, "ID2D1RadialGradientBrush::GetRadiusY", this.0)?.radius;
    Ok(Reply::ReturnSingle(tall.bits()))
}

/// ID2D1RadialGradientBrush::GetGradientStopCollection。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 色の並びの参照を一つ増やしてポインタを書く @test(sake::guests d2dradial::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_radial_stop_collection(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RadialGradientBrush::GetGradientStopCollection";
    given(API, &[out])?;
    let held = radial(ctx, API, this.0)?.stops;
    hand_over(ctx, API, held, out, Reply::Return(0))
}
