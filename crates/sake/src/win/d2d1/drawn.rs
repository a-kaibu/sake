//! 図形の縁を線で描く方法 (DrawRectangle、DrawEllipse、DrawGeometry) と、線の縁の作り方の選び方。

use super::D2d1;
use super::cover::upright;
use super::dashed::{Dashes, coursed, dashed};
use super::draw::{drawable_shape, drawn_rect, ink, paint, ready};
use super::factory::WRONG_FACTORY;
use super::figure::{Contour, Figure, Kind, Outline, ordered};
use super::frame::{banded, hoop, paved, squared, tiles};
use super::object::{Body, made, stranger};
use super::paint::{Canvas, Placed};
use super::queue::Step;
use super::stroke::Stroke;
use super::target::{change, target};
use super::widen::{Look, widened};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D2d1Case;
use crate::win::ctx::Ctx;
use crate::win::real::Real;

impl Canvas {
    /// 尖った角の、太さ `width` の線で引いた長方形 `rect` の置き方。
    ///
    /// # 契約
    /// - 拒む: [`Canvas::shape`] の断る遠い長方形は `WideDrawing`
    /// - 後: 滑らかで一つの長方形なら長方形を塗る置き方、画素ごとに塗る斜めの線は [`Canvas::tiled`] の置き方、他は並べた長方形の置き方。`winding` は塗り方 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self, [Real; 4], Real, bool) -> Result<Vec<Placed>, D2d1Case>)]
    fn framed(&self, rect: [Real; 4], width: Real, winding: bool) -> Result<Vec<Placed>, D2d1Case> {
        let tiles = tiles(rect, width);
        match tiles.as_slice() {
            [tile] if self.smooth && upright(self.matrix) => self.place(*tile).map(Vec::from_iter),
            [_, _, ..] if !self.smooth && !upright(self.matrix) => Ok(self.tiled(&tiles)),
            _ => self.shape(&Figure::of(paved(tiles, winding))).map(Vec::from_iter),
        }
    }

    /// 図形 `figure` の縁を、太さ `width` と書式 `style` の線で引いた置き方。
    ///
    /// # 契約
    /// - 拒む: 遠過ぎる線は `WideDrawing`、旗のある線を持つ道は `FlaggedSegments`
    /// - 後: 線の縁の輪郭を塗る置き方。有限でない数があるか、塗る画素が無ければ `None` @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Figure, Real, Option<&Stroke>) -> Result<Vec<Placed>, D2d1Case>)]
    fn lined(&self, figure: &Figure, width: Real, style: Option<&Stroke>) -> Result<Vec<Placed>, D2d1Case> {
        if !width.is_finite() || !self.matrix.iter().all(|value| value.is_finite()) {
            return Ok(Vec::new());
        }
        let (look, dashes) = (style.map_or(Look::PLAIN, Look::of), style.and_then(Dashes::of));
        if let [(outline, stages)] = figure.parts.as_slice()
            && stages.is_empty()
            && dashes.is_none()
        {
            let edges = match outline.kind {
                Kind::Rectangle(rect) if !rect.iter().all(|value| value.is_finite()) => return Ok(Vec::new()),
                Kind::Rectangle(rect) if squared(look.join) => return self.framed(rect, width, false),
                Kind::Rectangle(rect) => Some(banded(rect, width, look.join)),
                Kind::Round(rect, [across, down]) if across.equals(down) => Some(hoop(ordered(rect), across, width)),
                Kind::Round(..) | Kind::Path => None,
            };
            if let Some(contours) = edges {
                let edges = Outline { contours, ..Outline::empty() }.through(self.matrix);
                return if edges.finite() { self.traced(edges.contours, false).map(Vec::from_iter) } else { Ok(Vec::new()) };
            }
        }
        let mut contours: Vec<Contour> = Vec::new();
        for (outline, stages) in &figure.parts {
            if outline.flagged {
                return Err(D2d1Case::FlaggedSegments);
            }
            let (outline, course) = coursed(outline, stages);
            if !outline.finite() {
                return Ok(Vec::new());
            }
            contours.extend(match dashes.as_ref().filter(|dashes| !dashes.solid(course)) {
                Some(dashes) => dashed((&outline, course), self.matrix, width, (look, dashes))?,
                None => widened(&outline, self.matrix, width, look)?,
            });
        }
        self.traced(contours, true).map(Vec::from_iter)
    }
}

/// 線の書式のオブジェクト `style`。
///
/// # 契約
/// - 拒む: 線の書式のポインタでなければ `NotObject`
/// - 後: 書式。NULL なら `None`。描画先 `this` の工場の物でなければ D2DERR_WRONG_FACTORY を覚えて `Err` @test(sake::guests d2dstroke::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<D2d1>, &str, (u32, u32, u32), F) -> Result<Reply, End>)]
fn draw<F>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, brush, style): (u32, u32, u32), plan: F) -> Result<Reply, End>
where
    F: FnOnce(&Canvas, Option<&Stroke>) -> Result<Vec<Placed>, D2d1Case>,
{
    let Ok(style) = styled(ctx, api, (this, style))? else { return Ok(Reply::Return(0)) };
    paint(ctx, api, this, |dll, canvas| {
        let placed = plan(&canvas, style.as_ref()).map_err(|case| unsupported(api, case))?;
        placed.into_iter().map(|placed| {
            let source = ink(dll, api, brush, (&canvas, &placed))?;
            Ok(Step::Fill(placed, Box::new(source)))
        }).collect::<Result<Vec<Step>, End>>()
    })
}

/// ID2D1RenderTarget::DrawRectangle。
///
/// # 契約
/// - 拒む: 描画先かブラシか書式のポインタでないか、NULL の長方形か、遠過ぎる線なら `End`
/// - 後: 変換した長方形の縁に、太さの半分ずつ両側へ広がる線を引く。数が一つでも有限でなければ何も描かない @test(sake::guests d2dstroke::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va, u32, Real, u32)) -> Result<Reply, End>)]
pub(super) fn draw_rectangle(ctx: &mut Ctx<'_, '_, D2d1>, (this, rect, brush, width, style): (u32, Va, u32, Real, u32)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawRectangle";
    let rect = match drawn_rect(ctx, API, (this, rect), Some(brush))? {
        Ok(Some(rect)) => rect,
        Ok(None) => return Ok(Reply::Return(0)),
        Err(raised) => return Ok(raised),
    };
    draw(ctx, API, (this, brush, style), |canvas, style| match style {
        Some(_) => canvas.lined(&Figure::of(Outline::rectangle(rect)), width, style),
        None if rect.iter().chain(&canvas.matrix).chain(&[width]).all(|value| value.is_finite()) => canvas.framed(rect, width, true),
        None => Ok(Vec::new()),
    })
}

/// ID2D1RenderTarget::DrawEllipse。
///
/// # 契約
/// - 拒む: 描画先かブラシか書式のポインタでないか、NULL の楕円か、遠過ぎる線なら `End`
/// - 後: 変換した楕円の縁に、太さの半分ずつ両側へ広がる線を引く。数が一つでも有限でなければ何も描かない @test(sake::guests d2dstroke::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va, u32, Real, u32)) -> Result<Reply, End>)]
pub(super) fn draw_ellipse(ctx: &mut Ctx<'_, '_, D2d1>, (this, ellipse, brush, width, style): (u32, Va, u32, Real, u32)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawEllipse";
    let ellipse = match drawn_rect(ctx, API, (this, ellipse), Some(brush))? {
        Ok(Some(ellipse)) => ellipse,
        Ok(None) => return Ok(Reply::Return(0)),
        Err(raised) => return Ok(raised),
    };
    draw(ctx, API, (this, brush, style), |canvas, style| canvas.lined(&Figure::of(Outline::ellipse(ellipse)), width, style))
}

/// ID2D1RenderTarget::DrawGeometry。
///
/// # 契約
/// - 拒む: 描画先か図形かブラシか書式のポインタでないか、遠過ぎる線なら `End`
/// - 後: 変換した図形の縁に、太さの半分ずつ両側へ広がる線を引く。塗らない輪郭も引く @test(sake::guests d2dstroke::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, u32, u32, Real, u32)) -> Result<Reply, End>)]
pub(super) fn draw_geometry(ctx: &mut Ctx<'_, '_, D2d1>, (this, geometry, brush, width, style): (u32, u32, u32, Real, u32)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawGeometry";
    if !ready(ctx, API, this, Some(brush))? {
        return Ok(Reply::Return(0));
    }
    match drawable_shape(ctx, API, (this, geometry))? {
        Some(figure) => draw(ctx, API, (this, brush, style), |canvas, style| canvas.lined(&figure, width, style)),
        None => Ok(Reply::Return(0)),
    }
}
