//! 線と図形の縁を描く方法 (DrawLine、DrawRectangle、DrawRoundedRectangle、DrawEllipse、DrawGeometry) と、線の縁の作り方の選び方。

use super::D2d1;
use super::draw::{drawable_shape, drawn_rect, drawn_rounded, inked, paint, ready};
use super::factory::WRONG_FACTORY;
use super::figure::{Figure, Outline};
use super::object::{Body, made, stranger};
use super::paint::{Canvas, Placed};
use super::stroke::Stroke;
use super::target::{change, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::ComObject;
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;

/// 線の書式のオブジェクト `style`。
///
/// # 契約
/// - 拒む: 線の書式のポインタでなければ `NotObject`
/// - 後: 書式。NULL なら `None`。描画先 `this` の工場の物でなければ D2DERR_WRONG_FACTORY を覚えて `Err` @test(sake::guests d2dstroke::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, (u32, u32)) -> Result<Result<Option<Stroke>, ()>, End>)]
fn styled(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, style): (u32, u32)) -> Result<Result<Option<Stroke>, ()>, End> {
    if style == 0 {
        return Ok(Ok(None));
    }
    let (factory, body) = made(ctx.dll(), api, style)?;
    let Body::Stroke(stroke) = body else { return Err(stranger(api)) };
    let (foreign, stroke) = (factory != target(ctx.dll(), api, this)?.factory, stroke.clone());
    if foreign {
        change(ctx, api, this)?.record(WRONG_FACTORY);
        return Ok(Err(()));
    }
    Ok(Ok(Some(stroke)))
}

/// 描画先 `this` に、線の書式 `style` を読んで、`plan` の置き方をブラシ `brush` で塗る命令を足す。
///
/// # 契約
/// - 拒む: 描画先かブラシか書式のポインタでないか、`plan` の断る線なら `End`
/// - 後: 線を塗る命令が、溜めた命令の終わりにある。塗る画素が無ければ変わらない @test(sake::guests d2dstroke::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn<F>(&mut Ctx<D2d1>, &str, (u32, u32, u32), F) -> Result<Reply, End>)]
fn draw<F>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, brush, style): (u32, u32, u32), plan: F) -> Result<Reply, End>
where
    F: FnOnce(&Canvas, Option<&Stroke>) -> Result<Vec<Placed>, sake_vector::Refusal>,
{
    let Ok(style) = styled(ctx, api, (this, style))? else { return Ok(Reply::Return(0)) };
    paint(ctx, api, this, |dll, canvas| inked(dll, api, brush, (&canvas, plan(&canvas, style.as_ref()).map_err(D2d1Case::from))))
}

/// ID2D1RenderTarget::DrawRectangle。
///
/// # 契約
/// - 拒む: 描画先かブラシか書式のポインタでないか、NULL の長方形か、遠過ぎる線なら `End`
/// - 後: 変換した長方形の縁に、太さの半分ずつ両側へ広がる線を引く。数が一つでも有限でなければ何も描かない @test(sake::guests d2dstroke::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject, Real, ComObject)) -> Result<Reply, End>)]
pub(super) fn draw_rectangle(ctx: &mut Ctx<'_, '_, D2d1>, (this, rect, brush, width, style): (ComObject, Va, ComObject, Real, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawRectangle";
    drawn_rect(ctx, API, (this.0, rect), Some(brush.0), |ctx, rect| {
        draw(ctx, API, (this.0, brush.0, style.0), |canvas, style| match style {
            Some(_) => canvas.lined(&Figure::of(Outline::rectangle(rect)), width, style),
            None if rect.iter().chain(&canvas.matrix).chain(&[width]).all(|value| value.is_finite()) => canvas.framed(rect, width, true),
            None => Ok(Vec::new()),
        })
    })
}

/// ID2D1RenderTarget::DrawLine。
///
/// # 契約
/// - 拒む: 描画先かブラシか書式のポインタでないか、遠過ぎる線なら `End`
/// - 後: 変換した二点の間に、太さの半分ずつ両側へ広がる線を引く @test(sake::guests d2dline::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real, Real, Real, ComObject, Real, ComObject)) -> Result<Reply, End>)]
pub(super) fn draw_line(ctx: &mut Ctx<'_, '_, D2d1>, (this, x0, y0, x1, y1, brush, width, style): (ComObject, Real, Real, Real, Real, ComObject, Real, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawLine";
    if !ready(ctx, API, this.0, Some(brush.0))? {
        return Ok(Reply::Return(0));
    }
    draw(ctx, API, (this.0, brush.0, style.0), |canvas, style| canvas.lined(&Figure::of(Outline::segment([x0, y0], [x1, y1])), width, style))
}

/// ID2D1RenderTarget::DrawRoundedRectangle。
///
/// # 契約
/// - 拒む: 描画先かブラシか書式のポインタでないか、NULL の角の丸い長方形か、遠過ぎる線なら `End`
/// - 後: 変換した角の丸い長方形の縁に、太さの半分ずつ両側へ広がる線を引く @test(sake::guests d2dline::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject, Real, ComObject)) -> Result<Reply, End>)]
pub(super) fn draw_rounded_rectangle(ctx: &mut Ctx<'_, '_, D2d1>, (this, rect, brush, width, style): (ComObject, Va, ComObject, Real, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawRoundedRectangle";
    drawn_rounded(ctx, API, (this.0, rect), brush.0, |ctx, rounded| {
        draw(ctx, API, (this.0, brush.0, style.0), |canvas, style| canvas.lined(&Figure::of(Outline::rounded(rounded)), width, style))
    })
}

/// ID2D1RenderTarget::DrawEllipse。
///
/// # 契約
/// - 拒む: 描画先かブラシか書式のポインタでないか、NULL の楕円か、遠過ぎる線なら `End`
/// - 後: 変換した楕円の縁に、太さの半分ずつ両側へ広がる線を引く。数が一つでも有限でなければ何も描かない @test(sake::guests d2dstroke::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject, Real, ComObject)) -> Result<Reply, End>)]
pub(super) fn draw_ellipse(ctx: &mut Ctx<'_, '_, D2d1>, (this, ellipse, brush, width, style): (ComObject, Va, ComObject, Real, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawEllipse";
    drawn_rect(ctx, API, (this.0, ellipse), Some(brush.0), |ctx, ellipse| {
        draw(ctx, API, (this.0, brush.0, style.0), |canvas, style| canvas.lined(&Figure::of(Outline::ellipse(ellipse)), width, style))
    })
}

/// ID2D1RenderTarget::DrawGeometry。
///
/// # 契約
/// - 拒む: 描画先か図形かブラシか書式のポインタでないか、遠過ぎる線なら `End`
/// - 後: 変換した図形の縁に、太さの半分ずつ両側へ広がる線を引く。塗らない輪郭も引く @test(sake::guests d2dstroke::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject, ComObject, Real, ComObject)) -> Result<Reply, End>)]
pub(super) fn draw_geometry(ctx: &mut Ctx<'_, '_, D2d1>, (this, geometry, brush, width, style): (ComObject, ComObject, ComObject, Real, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawGeometry";
    if !ready(ctx, API, this.0, Some(brush.0))? {
        return Ok(Reply::Return(0));
    }
    match drawable_shape(ctx, API, (this.0, geometry.0))? {
        Some(figure) => draw(ctx, API, (this.0, brush.0, style.0), |canvas, style| canvas.lined(&figure, width, style)),
        None => Ok(Reply::Return(0)),
    }
}
