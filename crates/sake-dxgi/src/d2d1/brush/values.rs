//! ブラシとグラデーションの停止点の、値の読み書き。

use crate::d2d1::D2d1;
use crate::d2d1::factory::{answer, length, raw, reals};
use crate::d2d1::object::{given, hand_over};
use crate::d2d1::state::structure;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength};
use sake::win::ctx::Ctx;
use sake_vector::real::Real;
use super::{linear, look_of, set_look, solid, stops};

/// ID2D1Brush::SetOpacity。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 濃さをそのまま持つ (負、NaN、無限大も) @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_opacity(ctx: &mut Ctx<'_, '_, D2d1>, (this, opacity): (ComObject, Real)) -> Result<Reply, End> {
    const API: &str = "ID2D1Brush::SetOpacity";
    set_look(ctx, API, this.0, |look| look.opacity = opacity)
}

/// ID2D1Brush::SetTransform。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 行列をそのまま持つ @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, matrix): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Brush::SetTransform";
    given(API, &[matrix])?;
    match ctx.read_or_raise::<[u32; 6]>(matrix)? {
        Ok(matrix) => set_look(ctx, API, this.0, |look| look.matrix = reals(matrix)),
        Err(raised) => Ok(raised),
    }
}

/// ID2D1Brush::GetOpacity。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 濃さ (ST(0)) @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_opacity(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1Brush::GetOpacity";
    Ok(Reply::ReturnSingle(look_of(ctx.dll(), API, this.0)?.opacity.bits()))
}

/// ID2D1Brush::GetTransform。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 6 個の数を書く @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Brush::GetTransform";
    let matrix = raw(look_of(ctx.dll(), API, this.0)?.matrix);
    answer(ctx, API, out, &matrix)
}

/// ID2D1SolidColorBrush::SetColor。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 色をそのまま持つ @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_color(ctx: &mut Ctx<'_, '_, D2d1>, (this, color): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1SolidColorBrush::SetColor";
    given(API, &[color])?;
    match ctx.read_or_raise::<[u32; 4]>(color)? {
        Ok(color) => {
            solid(ctx, API, this.0)?.color = reals(color);
            Ok(Reply::Return(0))
        }
        Err(raised) => Ok(raised),
    }
}

/// ID2D1SolidColorBrush::GetColor。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 赤、緑、青、透けを書いて、書いた番地 @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_color(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1SolidColorBrush::GetColor";
    let color = raw(solid(ctx, API, this.0)?.color);
    structure(ctx, API, out, &color)
}

/// ID2D1LinearGradientBrush::SetStartPoint。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 始めの点をそのまま持つ @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_start_point(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y): (ComObject, Real, Real)) -> Result<Reply, End> {
    const API: &str = "ID2D1LinearGradientBrush::SetStartPoint";
    linear(ctx, API, this.0)?.start = [x, y];
    Ok(Reply::Return(0))
}

/// ID2D1LinearGradientBrush::GetStartPoint。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 始めの点を書いて、書いた番地 @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_start_point(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1LinearGradientBrush::GetStartPoint";
    let point = raw(linear(ctx, API, this.0)?.start);
    structure(ctx, API, out, &point)
}

/// ID2D1LinearGradientBrush::SetEndPoint。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 終わりの点をそのまま持つ @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_end_point(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y): (ComObject, Real, Real)) -> Result<Reply, End> {
    const API: &str = "ID2D1LinearGradientBrush::SetEndPoint";
    linear(ctx, API, this.0)?.end = [x, y];
    Ok(Reply::Return(0))
}

/// ID2D1LinearGradientBrush::GetEndPoint。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 終わりの点を書いて、書いた番地 @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_end_point(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1LinearGradientBrush::GetEndPoint";
    let point = raw(linear(ctx, API, this.0)?.end);
    structure(ctx, API, out, &point)
}

/// ID2D1LinearGradientBrush::GetGradientStopCollection。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 色の並びの参照を一つ増やしてポインタを書く @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_gradient_stop_collection(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1LinearGradientBrush::GetGradientStopCollection";
    given(API, &[out])?;
    let stops = linear(ctx, API, this.0)?.stops;
    hand_over(ctx, API, stops, out, Reply::Return(0))
}

/// ID2D1GradientStopCollection::GetGradientStopCount。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 色の数 @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_gradient_stop_count(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetGradientStopCount";
    Ok(Reply::Return(length(stops(ctx.dll(), API, this.0)?.stops.len())?))
}

/// ID2D1GradientStopCollection::GetGradientStops。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 初めの `count` 色を順に書く。持つ色より後の欄は変えない @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_gradient_stops(ctx: &mut Ctx<'_, '_, D2d1>, (this, out, count): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetGradientStops";
    let held = &stops(ctx.dll(), API, this.0)?.stops;
    let words: Vec<u32> = held.iter().take(sake::guest::host_len(count.0)).flatten().copied().collect();
    answer(ctx, API, out, &words)
}

/// ID2D1GradientStopCollection::GetColorInterpolationGamma。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 混ぜ方 @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_color_interpolation_gamma(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetColorInterpolationGamma";
    Ok(Reply::Return(stops(ctx.dll(), API, this.0)?.gamma))
}

/// ID2D1GradientStopCollection::GetExtendMode。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 範囲の外の塗り方 @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_extend_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetExtendMode";
    Ok(Reply::Return(stops(ctx.dll(), API, this.0)?.extend))
}
