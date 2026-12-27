//! 描く方法 (Clear、FillRectangle、DrawBitmap、切り抜き) と、描いた物をウィンドウへ見せる仕事。
//!
//! 誤りは返さず、初めの一つを [`super::scene::Scene`] が覚える。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use super::D2d1;
use super::blend;
use super::brush::{Linear, Stops, stops};
use sake_d2d1_core::state::Modes;
use super::factory::{E_INVALIDARG, WRONG_FACTORY, reals};
use super::figure::{Figure, Outline};
use super::form::{BGRA, Format, IGNORED, count};
use super::image::{Area, Image};
use super::object::{Body, Thing, given, made, stranger, thing};
use super::path::Path;
use super::paint::{Canvas, Clip, Placed, Source};
use super::picture::Drawing;
use super::queue::{Queue, Step};
use super::ramp::{Gradient, Ramp, Stop};
use super::scene::WRONG_STATE;
use super::target::{Place, Target, WRONG_DOMAIN, change, optional, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber, Hbitmap};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;

/// D2DERR_INCOMPATIBLE_BRUSH_TYPES。
const INCOMPATIBLE_BRUSHES: u32 = 0x8899_0018;
/// D2DERR_BITMAP_BOUND_AS_TARGET。
const BOUND_AS_TARGET: u32 = 0x8899_0025;
/// 最後の引き方 (D2D1_BITMAP_INTERPOLATION_MODE_LINEAR)。
const LAST_SAMPLING: u32 = 1;

/// 描画先 `this` が、物 `used` を使って描いてよいか。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、`used` が装置の物でなければ `NotObject`、混ぜ方か長さの単位を変えていれば `UnmeasuredModes`
/// - 後: 描いている間でないか、描く先が無ければ D2DERR_WRONG_STATE、`used` が他の装置の物なら D2DERR_WRONG_RESOURCE_DOMAIN を覚えて `false` @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Option<u32>) -> Result<bool, End>)]
pub(super) fn ready(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, used: Option<u32>) -> Result<bool, End> {
    let device = thing(ctx.dll(), api, this)?.0;
    let foreign = match used {
        Some(used) => thing(ctx.dll(), api, used)?.0 != device,
        None => false,
    };
    let Target { scene, state, place, modes, .. } = change(ctx, api, this)?;
    let ready = scene.draws(state.tags);
    if ready && *place == Place::Context {
        scene.record(WRONG_STATE, state.tags);
        return Ok(false);
    }
    if ready && *modes != Modes::PLAIN {
        return Err(unsupported(api, D2d1Case::UnmeasuredModes));
    }
    if ready && foreign {
        scene.record(WRONG_DOMAIN, state.tags);
    }
    Ok(ready && !foreign)
}

impl Target {
    /// 誤り `code` を、今の印で覚える。
    ///
    /// # 契約
    /// - 後: 覚えた誤りが無ければ `code` を覚える @test(sake::guests d2dbegin::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub(super) fn record(&mut self, code: u32) {
        self.scene.record(code, self.state.tags);
    }

    /// 次の命令の描く決まり。
    ///
    /// # 契約
    /// - 後: 残っている切り抜きの中に、今の変換と滑らかさで描く @test(sake::guests d2dpaint::the_default_host_matches_windows)
    pub(super) fn canvas(&self) -> Canvas {
        let world = reals(self.state.matrix);
        let matrix = super::cover::device(world, self.dots);
        let scale = super::cover::device(sake_vector::matrix::IDENTITY, self.dots);
        Canvas { pixels: self.pixels, area: self.queue.room(Area::whole(self.pixels.into())), matrix, world, scale, smooth: self.state.smoothing == 0 }
    }
}

/// 描画先 `this` に、`plan` の決めた描く命令を順に足す。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `NotObject`、色を 1 バイトずつ持たない描画先は `UnpaintedFormat`、`plan` の断った使い方なら `End`
/// - 後: 決めた命令が、溜めた命令の終わりにある。描く物が無ければ変わらない @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn<P, F>(&mut Ctx<D2d1>, &str, u32, F) -> Result<Reply, End>)]
pub(super) fn paint<P, F>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, plan: F) -> Result<Reply, End>
where
    P: IntoIterator<Item = Step>,
    F: FnOnce(&D2d1, Canvas) -> Result<P, End>,
{
    let held = target(ctx.dll(), api, this)?;
    if held.format.order().is_none() {
        return Err(unsupported(api, D2d1Case::UnpaintedFormat));
    }
    let steps = plan(ctx.dll(), held.canvas())?;
    let queue = &mut change(ctx, api, this)?.queue;
    for step in steps {
        queue.add(step);
    }
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::Clear。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 切り抜きの中を、変換を見ずに色で塗り替える。NULL の色は透けた黒で、透けを見ない描画先では透けを 1 とする @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn clear(ctx: &mut Ctx<'_, '_, D2d1>, (this, color): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::Clear";
    let [red, green, blue, alpha] = match optional::<4>(ctx, color)? {
        Ok(color) => reals(color.absent(Absent::Omitted, [0; 4])),
        Err(raised) => return Ok(raised),
    };
    if !ready(ctx, API, this.0, None)? {
        return Ok(Reply::Return(0));
    }
    let alpha = if target(ctx.dll(), API, this.0)?.format.alpha == IGNORED { Real::ONE } else { alpha };
    paint(ctx, API, this.0, |_, canvas| Ok(Some(Step::Clear(blend::solid([red, green, blue, alpha], Real::ONE), canvas.area))))
}

/// 色の並び `held` と線のグラデーション。
///
/// # 契約
/// - 後: 並びの位置と色を単精度にした値 @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn gradient(held: &Stops, (start, end): ([Real; 2], [Real; 2])) -> Gradient {
    let colors = held.stops.iter().map(|stop| {
        let [at, red, green, blue, alpha] = reals(*stop);
        Stop { at, color: [red, green, blue, alpha] }
    });
    Gradient { stops: colors.collect(), gamma: held.gamma, extend: held.extend, start, end }
}

/// 字の色に使う線形グラデーションのブラシ `brush` の、画素ごとの色。ブラシでないか単色なら `None`。
///
/// # 契約
/// - 拒む: 濃さが 1 でない、端の色を続けない、sRGB で混ぜない、色が二つでないブラシと、恒等でない変換は `UnmeasuredText`
/// - 後: ブラシの画素ごとの色 @test(sake::guests d2dgradtext::the_default_host_matches_windows)
pub(super) fn gradient_ink(dll: &D2d1, api: &'static str, brush: u32, canvas: &Canvas) -> Result<Option<Ramp>, End> {
    let Thing::Linear(Linear { look, start, end, stops: held }) = thing(dll, api, brush)?.1 else { return Ok(None) };
    let held = stops(dll, api, *held)?;
    let plain = look.opacity.equals(Real::ONE) && look.matrix == sake_vector::matrix::IDENTITY && canvas.matrix == sake_vector::matrix::IDENTITY;
    // D2D1_EXTEND_MODE_CLAMP と D2D1_GAMMA_2_2 の二色の並びだけを測った。
    if !plain || held.gamma != 0 || held.extend != 0 || held.stops.len() != 2 {
        return Err(unsupported(api, D2d1Case::UnmeasuredText));
    }
    Ramp::spread(gradient(held, (*start, *end)), look, canvas).map(Some).map_err(|case| unsupported(api, D2d1Case::from(case)))
}

/// ブラシ `brush` で、`canvas` の `placed` を塗る色。
///
/// # 契約
/// - 拒む: ブラシのポインタでなければ `NotObject`、[`Ramp::new`] の断る使い方
/// - 後: 濃さを掛けた単色か、グラデーションの色 @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn ink(dll: &D2d1, api: &'static str, brush: u32, placed: (&Canvas, &Placed)) -> Result<Source, End> {
    match thing(dll, api, brush)?.1 {
        Thing::Solid(solid) => Ok(Source::Solid(blend::solid(solid.color, solid.look.opacity))),
        Thing::Linear(Linear { look, start, end, stops: held }) => {
            let held = stops(dll, api, *held)?;
            Ramp::new(gradient(held, (*start, *end)), look, placed).map(Source::Ramp).map_err(|case| unsupported(api, D2d1Case::from(case)))
        }
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Stops(_) | Thing::Shared(_) => Err(stranger(api)),
    }
}

/// 描画先 `this` に、物 `used` で描く長方形か楕円の番地 `rect` を読み、描いてよければ `draw` に渡す。
///
/// # 契約
/// - 拒む: 描画先か `used` のポインタでないか、NULL の番地か、`draw` が断れば `End`
/// - 後: 描いてよければ `draw` の答え、[`ready`] が断れば何も描かない、触れられなければ access violation の答え @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn<F>(&mut Ctx<D2d1>, &str, (u32, Va), Option<u32>, F) -> Result<Reply, End>)]
pub(super) fn drawn_rect<F>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, rect): (u32, Va), used: Option<u32>, draw: F) -> Result<Reply, End>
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
pub(super) fn drawn_rounded<F>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, rect): (u32, Va), brush: u32, draw: F) -> Result<Reply, End>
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
pub(super) fn fill_rounded_rectangle(ctx: &mut Ctx<'_, '_, D2d1>, (this, rect, brush): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::FillRoundedRectangle";
    drawn_rounded(ctx, API, (this.0, rect), brush.0, |ctx, rounded| fill(ctx, API, (this.0, brush.0), &Figure::of(Outline::rounded(rounded))))
}

/// 置き方 `placed` をブラシ `brush` で塗る命令の並び。
///
/// # 契約
/// - 拒む: `placed` の断る遠い形と、[`ink`] の断るブラシなら `End`
/// - 後: 置き方ごとの塗る命令 @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(super) fn inked<P: IntoIterator<Item = Placed>>(dll: &D2d1, api: &'static str, brush: u32, (canvas, placed): (&Canvas, Result<P, D2d1Case>)) -> Result<Vec<Step>, End> {
    let mut steps = Vec::new();
    for placed in placed.map_err(|case| unsupported(api, case))? {
        let source = ink(dll, api, brush, (canvas, &placed))?;
        steps.push(Step::Fill(placed, Box::new(source)));
    }
    Ok(steps)
}

/// ID2D1RenderTarget::FillRectangle。
///
/// # 契約
/// - 拒む: 描画先かブラシのポインタでないか、NULL の長方形か、遠過ぎる長方形なら `End`
/// - 後: 変換した長方形をブラシの色で塗る。数が一つでも有限でなければ何も描かない @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn fill_rectangle(ctx: &mut Ctx<'_, '_, D2d1>, (this, rect, brush): (ComObject, Va, ComObject)) -> Result<Reply, End> {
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
pub(super) fn fill_ellipse(ctx: &mut Ctx<'_, '_, D2d1>, (this, ellipse, brush): (ComObject, Va, ComObject)) -> Result<Reply, End> {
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
pub(super) fn drawable_shape(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, geometry): (u32, u32)) -> Result<Option<Figure>, End> {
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
pub(super) fn fill_geometry(ctx: &mut Ctx<'_, '_, D2d1>, (this, geometry, brush, mask): (ComObject, ComObject, ComObject, Hbitmap)) -> Result<Reply, End> {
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

/// ビットマップ `drawing` の範囲 `source` を、決まり `canvas` で `place` に描くときの、塗る長方形と色。
///
/// # 契約
/// - 拒む: 遠過ぎる長方形か、固定小数点で引けない位置か、色を 1 バイトずつ持たない形式
/// - 後: 長方形を塗るのと同じ縁の置き方と、引いた色。描く物が無ければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn spread(canvas: &Canvas, drawing: Drawing, place: Option<[Real; 4]>, source: Option<[Real; 4]>) -> Result<Option<(Placed, Source)>, D2d1Case> {
    let Some(taken) = drawing.taken(place, source) else { return Ok(None) };
    let Some(placed) = canvas.place(taken.place)? else { return Ok(None) };
    Ok(drawing.picture(canvas, &placed, &taken)?.map(|picture| (placed, Source::Picture(picture))))
}

/// ID2D1RenderTarget::DrawBitmap。
///
/// # 契約
/// - 拒む: 描画先かビットマップのポインタでないか、遠過ぎる長方形か、色を 1 バイトずつ持たない形式なら `End`
/// - 後: ビットマップの範囲を長方形に伸ばして描く。知らない引き方は E_INVALIDARG、描く先のビットマップは D2DERR_BITMAP_BOUND_AS_TARGET を覚える @test(sake::guests d2dbitmap::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject, Va, Real, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn draw_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, bitmap, place, opacity, sampling, source): (ComObject, ComObject, Va, Real, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawBitmap";
    let place = match optional::<4>(ctx, place)? {
        Ok(place) => place.map(reals),
        Err(raised) => return Ok(raised),
    };
    let source = match optional::<4>(ctx, source)? {
        Ok(source) => source.map(reals),
        Err(raised) => return Ok(raised),
    };
    if !ready(ctx, API, this.0, Some(bitmap.0))? {
        return Ok(Reply::Return(0));
    }
    let held = change(ctx, API, this.0)?;
    if sampling.0 > LAST_SAMPLING {
        held.record(E_INVALIDARG);
        return Ok(Reply::Return(0));
    }
    if held.place.bitmap() == Some(bitmap.0) {
        held.record(BOUND_AS_TARGET);
        return Ok(Reply::Return(0));
    }
    paint(ctx, API, this.0, |dll, canvas| {
        let held = super::bitmap::bitmap(dll, API, bitmap.0)?;
        let drawing = Drawing { image: held.image.clone(), scale: held.scale, opacity, linear: sampling.0 == LAST_SAMPLING, opaque: false };
        let planned = spread(&canvas, drawing, place, source).map_err(|case| unsupported(API, case))?;
        Ok(planned.map(|(placed, source)| Step::Fill(placed, Box::new(source))))
    })
}

/// ID2D1DeviceContext::DrawBitmap (D2D1_INTERPOLATION_MODE を受ける方)。
///
/// # 契約
/// - 拒む: 混ぜ方が最も近い画素 (0) と線形 (1) でないか、視点の行列があれば `End`。他は [`draw_bitmap`] の拒むもの
/// - 後: [`draw_bitmap`] と同じ画素 @test(sake::guests d2dbitmap1::the_default_host_matches_windows)
pub(super) fn draw_interpolated_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, bitmap, place, opacity, mode, source, view): (ComObject, ComObject, Va, Real, EnumNumber, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DeviceContext::DrawBitmap";
    if mode.0 > LAST_SAMPLING {
        return Err(unsupported(API, D2d1Case::Interpolation));
    }
    if view.get() != 0 {
        return Err(unsupported(API, D2d1Case::Perspective));
    }
    draw_bitmap(ctx, (this, bitmap, place, opacity, mode, source))
}

/// ID2D1RenderTarget::PushAxisAlignedClip。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の長方形か、有限でない縁なら `End`
/// - 後: 変換した長方形を囲む切り抜きを積む。知らない滑らかさは E_INVALIDARG を覚えて積まない @test(sake::guests d2dbegin::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn push_axis_aligned_clip(ctx: &mut Ctx<'_, '_, D2d1>, (this, rect, mode): (ComObject, Va, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::PushAxisAlignedClip";
    drawn_rect(ctx, API, (this.0, rect), None, |ctx, rect| {
        let held = change(ctx, API, this.0)?;
        if mode.0 > sake_d2d1_core::state::LAST_SMOOTHING {
            held.record(E_INVALIDARG);
            return Ok(Reply::Return(0));
        }
        let canvas = Canvas { smooth: mode.0 == 0, ..held.canvas() };
        let clip = Clip::new(&canvas, rect).map_err(|case| unsupported(API, D2d1Case::from(case)))?;
        held.scene.push();
        held.queue.add(Step::Push(clip));
        Ok(Reply::Return(0))
    })
}

/// ID2D1RenderTarget::PopAxisAlignedClip。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 一番内側の切り抜きを外し、滑らかな縁の画素を積む前の画素と混ぜる。切り抜きが無ければ D2DERR_PUSH_POP_UNBALANCED を覚える @test(sake::guests d2dbegin::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn pop_axis_aligned_clip(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::PopAxisAlignedClip";
    if ready(ctx, API, this.0, None)? {
        let Target { scene, state, queue, .. } = change(ctx, API, this.0)?;
        if scene.pop(state.tags) {
            queue.add(Step::Pop);
        }
    }
    Ok(Reply::Return(0))
}

/// 描いた画素 `image` を、大きさ `client` のクライアント領域に見せる画素 (青、緑、赤、0)。
///
/// # 契約
/// - 拒む: 大き過ぎる領域は `HugeImage`
/// - 後: 描画先か領域に画素が無ければ `None` で、ウィンドウは元のまま。大きさが同じならそのまま、違えば周りの画素と混ぜて全体に伸ばす @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn shown(image: &Image, client: [u32; 2]) -> Result<Option<Vec<u8>>, D2d1Case> {
    if client.contains(&0) || image.pixels().contains(&0) {
        return Ok(None);
    }
    let bytes = |image: &Image| Area::whole(client.into()).places().filter_map(|(x, y)| image.color(Point { x, y })).flat_map(|[blue, green, red, _]| [blue, green, red, 0]).collect();
    if image.pixels() == client {
        return Ok(Some(bytes(image)));
    }
    let mut stretched = Image::new(client, Format { code: BGRA, alpha: IGNORED }).ok_or(D2d1Case::HugeImage)?;
    let one = Real::ONE;
    let matrix = [one, Real::ZERO, Real::ZERO, one, Real::ZERO, Real::ZERO];
    let canvas = Canvas { pixels: client, area: Area::whole(client.into()), matrix, world: matrix, scale: matrix, smooth: true };
    let [width, height] = client.map(count);
    let drawing = Drawing { image: image.clone(), scale: [one, one], opacity: one, linear: true, opaque: true };
    if let Some((placed, source)) = spread(&canvas, drawing, Some([Real::ZERO, Real::ZERO, width, height]), None)? {
        placed.fill(&mut stretched, &source);
    }
    Ok(Some(bytes(&stretched)))
}

/// 描画先 `this` の溜めた命令を画素にする。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `NotObject`
/// - 後: 描く先のビットマップの今の画素に、溜めた命令を順に描く。描く先の無い文脈は命令を溜めない @test(sake::guests d2dorder::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ビットマップを書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<(), End>)]
pub(super) fn settle(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<(), End> {
    let Some(bitmap) = super::target::surface(ctx, api, this)? else { return Ok(()) };
    let shared = match thing(ctx.dll(), api, bitmap)?.1 {
        Thing::Shared(shared) => Some(*shared),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Stops(_) => None,
    };
    if shared.is_some() && !target(ctx.dll(), api, this)?.queue.pending() {
        return Ok(());
    }
    let mut queue = core::mem::replace(&mut change(ctx, api, this)?.queue, Queue::new());
    match shared {
        Some(shared) => super::surface::run(ctx, api, shared, &mut queue)?,
        None => queue.run(&mut super::bitmap::change(ctx, api, bitmap)?.image),
    }
    change(ctx, api, this)?.queue = queue;
    Ok(())
}

/// ウィンドウの描画先 `this` の画素を、ウィンドウに見せる。
///
/// # 契約
/// - 拒む: ウィンドウが無くなっていれば `LostWindow`、[`shown`] の断る使い方
/// - 後: クライアント領域の画素が、描いた画素になる。合わせた描画先なら何もしない @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ウィンドウの面を書き換えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<(), End>)]
pub(super) fn present(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<(), End> {
    let hwnd = match target(ctx.dll(), api, this)?.place {
        Place::Window { hwnd, .. } => hwnd,
        Place::Dc { .. } => return super::dc::store(ctx, api, this),
        Place::Bitmap(_) | Place::Context | Place::Bound(_) => return Ok(()),
    };
    let Some(bitmap) = super::target::surface(ctx, api, this)? else { return Ok(()) };
    let image = &super::bitmap::bitmap(ctx.dll(), api, bitmap)?.image;
    let client = super::needs::client_size(ctx, hwnd).ok_or(unsupported(api, D2d1Case::LostWindow))?;
    let (hwnd, pixels) = (hwnd, shown(image, client).map_err(|case| unsupported(api, case))?);
    if let Some(pixels) = pixels {
        super::needs::show_on_window(ctx, hwnd, pixels)?;
    }
    Ok(())
}
