//! 矩形・角の丸い矩形・楕円・ジオメトリの塗り。

use sake_num::{Absent, OrAbsent as _};
use crate::d2d1::D2d1;
use crate::d2d1::factory::{WRONG_FACTORY, reals};
use crate::d2d1::figure::{Figure, Outline};
use crate::d2d1::object::{Body, given, made, stranger};
use crate::d2d1::path::Path;
use crate::d2d1::scene::WRONG_STATE;
use crate::d2d1::target::{change, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, Hbitmap};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;
use super::{INCOMPATIBLE_BRUSHES, inked, paint, ready};

/// 描画先 `this` に、物 `used` で描く長方形か楕円の番地 `rect` を読み、描いてよければ `draw` に渡す。
///
/// # 契約
/// - 拒む: 描画先か `used` のポインタでないか、NULL の番地か、`draw` が断れば `End`
/// - 後: 描いてよければ `draw` の答え、[`ready`] が断れば何も描かない、触れられなければ access violation の答え @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn<F>(&mut Ctx<D2d1>, &str, (u32, Va), Option<u32>, F) -> Result<Reply, End>)]
pub(in crate::d2d1) fn drawn_rect<F>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, rect): (u32, Va), used: Option<u32>, draw: F) -> Result<Reply, End>
where
    F: FnOnce(&mut Ctx<'_, '_, D2d1>, [Real; 4]) -> Result<Reply, End>,
{
    given(api, &[rect])?;
    let rect = match ctx.read_or_raise::<[u32; 4]>(rect)? {
        Ok(rect) => reals(rect),
        Err(raised) => return Ok(raised),
    };
    if ready(ctx, api, this, used)? { draw(ctx, rect) } else { Ok(Reply::Return(0)) }
}

/// 描画先 `this` に、ブラシ `brush` で描く角の丸い長方形 (D2D1_ROUNDED_RECT) の番地 `rect` を読み、描いてよければ `draw` に渡す。
///
/// # 契約
/// - 拒む: 描画先かブラシのポインタでないか、NULL の番地か、`draw` が断れば `End`
/// - 後: 描いてよければ `draw` の答え、[`ready`] が断れば何も描かない、触れられなければ access violation の答え @test(sake::guests d2dline::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn<F>(&mut Ctx<D2d1>, &str, (u32, Va), u32, F) -> Result<Reply, End>)]
pub(in crate::d2d1) fn drawn_rounded<F>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, rect): (u32, Va), brush: u32, draw: F) -> Result<Reply, End>
where
    F: FnOnce(&mut Ctx<'_, '_, D2d1>, [Real; 6]) -> Result<Reply, End>,
{
    given(api, &[rect])?;
    let rect = match ctx.read_or_raise::<[u32; 6]>(rect)? {
        Ok(rect) => reals(rect),
        Err(raised) => return Ok(raised),
    };
    if ready(ctx, api, this, Some(brush))? { draw(ctx, rect) } else { Ok(Reply::Return(0)) }
}

/// ID2D1RenderTarget::FillRoundedRectangle。
///
/// # 契約
/// - 拒む: 描画先かブラシのポインタでないか、NULL の角の丸い長方形か、遠過ぎる図形なら `End`
/// - 後: 変換した角の丸い長方形をブラシの色で塗る @test(sake::guests d2dline::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn fill_rounded_rectangle(ctx: &mut Ctx<'_, '_, D2d1>, (this, rect, brush): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::FillRoundedRectangle";
    drawn_rounded(ctx, API, (this.0, rect), brush.0, |ctx, rounded| fill(ctx, API, (this.0, brush.0), &Figure::of(Outline::rounded(rounded))))
}

/// ID2D1RenderTarget::FillRectangle。
///
/// # 契約
/// - 拒む: 描画先かブラシのポインタでないか、NULL の長方形か、遠過ぎる長方形なら `End`
/// - 後: 変換した長方形をブラシの色で塗る。数が一つでも有限でなければ何も描かない @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn fill_rectangle(ctx: &mut Ctx<'_, '_, D2d1>, (this, rect, brush): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::FillRectangle";
    drawn_rect(ctx, API, (this.0, rect), Some(brush.0), |ctx, rect| {
        paint(ctx, API, this.0, |dll, canvas| inked(dll, API, brush.0, (&canvas, canvas.place(rect).map_err(D2d1Case::from))))
    })
}

/// 描画先 `this` に、図形 `figure` をブラシ `brush` で塗る命令を足す。
///
/// # 契約
/// - 拒む: 描画先かブラシのポインタでないか、遠過ぎる図形なら `End`
/// - 後: 図形を塗る命令が、溜めた命令の終わりにある。塗る画素が無ければ変わらない @test(sake::guests d2dgeom::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, (u32, u32), &Figure) -> Result<Reply, End>)]
fn fill(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, brush): (u32, u32), figure: &Figure) -> Result<Reply, End> {
    paint(ctx, api, this, |dll, canvas| inked(dll, api, brush, (&canvas, canvas.shape(figure).map_err(D2d1Case::from))))
}

/// ID2D1RenderTarget::FillEllipse。
///
/// # 契約
/// - 拒む: 描画先かブラシのポインタでないか、NULL の楕円か、遠過ぎる楕円なら `End`
/// - 後: 変換した楕円をブラシの色で塗る。数が一つでも有限でなければ何も描かない @test(sake::guests d2dshape::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn fill_ellipse(ctx: &mut Ctx<'_, '_, D2d1>, (this, ellipse, brush): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::FillEllipse";
    drawn_rect(ctx, API, (this.0, ellipse), Some(brush.0), |ctx, ellipse| fill(ctx, API, (this.0, brush.0), &Figure::of(Outline::ellipse(ellipse))))
}

/// 図形のオブジェクト `geometry` の図形。
///
/// # 契約
/// - 拒む: 図形のポインタでなければ `NotObject`
/// - 後: 集まりは元の図形を並びの順に、変換は内側から順に持つ図形。誤り無く閉じていない道があれば `None` @test(sake::guests d2dgeom::the_default_host_matches_windows)
fn shape_of(dll: &D2d1, api: &'static str, geometry: u32) -> Result<Option<Figure>, End> {
    let mut waiting = vec![(geometry, Vec::new())];
    let (mut parts, mut winding) = (Vec::new(), None);
    while let Some((geometry, stages)) = waiting.pop() {
        let outline = match made(dll, api, geometry)?.1 {
            Body::Rectangle(rect) => Outline::rectangle(*rect),
            Body::Rounded(rect) => Outline::rounded(*rect),
            Body::Ellipse(ellipse) => Outline::ellipse(*ellipse),
            Body::Path(Path::Closed(Some(_)), outline) => outline.clone(),
            Body::Path(..) => return Ok(None),
            Body::Transformed(source, matrix) => {
                waiting.push((*source, core::iter::once(*matrix).chain(stages).collect()));
                continue;
            }
            Body::Group(group) => {
                winding = winding.or(Some(group.mode != 0));
                waiting.extend(group.sources.iter().rev().map(|source| (*source, stages.clone())));
                continue;
            }
            Body::Stroke(_) | Body::Block(..) => return Err(stranger(api)),
        };
        winding = winding.or(Some(outline.winding));
        parts.push((outline, stages));
    }
    Ok(Some(Figure { parts, winding: winding.absent(Absent::Empty, false) }))
}

/// 描画先 `this` に、図形 `geometry` を描くときの図形。
///
/// # 契約
/// - 拒む: 図形のポインタでなければ `NotObject`
/// - 後: 描ける図形。他の工場の図形は D2DERR_WRONG_FACTORY、誤り無く閉じていない道は D2DERR_WRONG_STATE を覚えて `None` @test(sake::guests d2dgeom::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, (u32, u32)) -> Result<Option<Figure>, End>)]
pub(in crate::d2d1) fn drawable_shape(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, geometry): (u32, u32)) -> Result<Option<Figure>, End> {
    let foreign = made(ctx.dll(), api, geometry)?.0 != target(ctx.dll(), api, this)?.factory;
    let figure = shape_of(ctx.dll(), api, geometry)?;
    if foreign || figure.is_none() {
        change(ctx, api, this)?.record(if foreign { WRONG_FACTORY } else { WRONG_STATE });
        return Ok(None);
    }
    Ok(figure)
}

/// ID2D1RenderTarget::FillGeometry。
///
/// # 契約
/// - 拒む: 描画先か図形かブラシのポインタでないか、遠過ぎる図形なら `End`
/// - 後: 変換した図形をブラシの色で塗る。濃さのブラシは、ビットマップのブラシで塗るのでなければ D2DERR_INCOMPATIBLE_BRUSH_TYPES を覚える @test(sake::guests d2dgeom::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject, ComObject, Hbitmap)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn fill_geometry(ctx: &mut Ctx<'_, '_, D2d1>, (this, geometry, brush, mask): (ComObject, ComObject, ComObject, Hbitmap)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::FillGeometry";
    if !ready(ctx, API, this.0, Some(brush.0))? {
        return Ok(Reply::Return(0));
    }
    if mask.0 != 0 {
        change(ctx, API, this.0)?.record(INCOMPATIBLE_BRUSHES);
        return Ok(Reply::Return(0));
    }
    match drawable_shape(ctx, API, (this.0, geometry.0))? {
        Some(figure) => fill(ctx, API, (this.0, brush.0), &figure),
        None => Ok(Reply::Return(0)),
    }
}
