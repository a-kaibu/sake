//! 描く方法 (Clear、FillRectangle、DrawBitmap、切り抜き) と、描いた物をウィンドウへ見せる仕事。
//!
//! 誤りは返さず、初めの一つを [`super::scene::Scene`] が覚える。

use sake_vector::color::Route;
use sake_vector::ramp::Mix;
use sake_num::{Absent, OrAbsent as _};
use super::D2d1;
use super::blend;
use super::brush::{Linear, Stops, stops};
use sake_d2d1_core::state::Modes;
use super::factory::{E_INVALIDARG, reals};
use super::form::IGNORED;
use super::image::Area;
use super::object::{Thing, stranger, thing};
use super::paint::{Canvas, Clip, Placed, Source};
use super::queue::{Queue, Step};
use super::ramp::{Circle, Gradient, Radial, Ramp, Stop};
use super::scene::WRONG_STATE;
use super::target::{Place, Target, WRONG_DOMAIN, change, optional, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;

pub(super) mod blit;
mod fill;
mod images;
pub(super) use fill::{drawn_rect, drawn_rounded, fill_rounded_rectangle, fill_rectangle, fill_ellipse, drawable_shape, fill_geometry};
pub(super) use images::{spread, draw_bitmap, draw_interpolated_bitmap};

/// D2DERR_INCOMPATIBLE_BRUSH_TYPES。
pub(super) const INCOMPATIBLE_BRUSHES: u32 = 0x8899_0018;

/// D2DERR_BITMAP_BOUND_AS_TARGET。
pub(super) const BOUND_AS_TARGET: u32 = 0x8899_0025;

/// 最後の引き方 (D2D1_BITMAP_INTERPOLATION_MODE_LINEAR)。
pub(super) const LAST_SAMPLING: u32 = 1;

/// 描画先 `this` が、物 `used` を使って描いてよいか。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、`used` が装置の物でなければ `NotObject`、混ぜ方か長さの単位を変えていれば `UnmeasuredModes`
/// - 後: 描いている間でないか、描く先が無ければ D2DERR_WRONG_STATE、`used` が他の装置の物なら D2DERR_WRONG_RESOURCE_DOMAIN、描けないビットマップのブラシは [`super::brush::bitmap::fault`] の誤りを覚えて `false` @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Option<u32>) -> Result<bool, End>)]
pub(super) fn ready(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, used: Option<u32>) -> Result<bool, End> {
    let device = thing(ctx.dll(), api, this)?.0;
    let foreign = match used {
        Some(used) => thing(ctx.dll(), api, used)?.0 != device,
        None => false,
    };
    let fault = match used {
        Some(used) => super::brush::bitmap::fault(ctx.dll(), api, used)?,
        None => None,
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
    } else if ready && let Some(fault) = fault {
        scene.record(fault, state.tags);
    }
    Ok(ready && !foreign && fault.is_none())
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
    let held = target(ctx.dll(), API, this.0)?;
    // レイヤーの中は透けを持つので、透けを見ない描画先でも色の透けのまま塗る (guest/d2dlayer.golden の layer.clear)。
    let alpha = if held.format.alpha == IGNORED && !held.queue.layered() { Real::ONE } else { alpha };
    paint(ctx, API, this.0, |_, canvas| Ok(Some(Step::Clear(blend::solid([red, green, blue, alpha], Real::ONE), canvas.area))))
}

/// 色の並び `held` と線のグラデーション。
///
/// # 契約
/// - 後: 並びの位置と色を単精度にした値 @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn gradient(api: &'static str, held: &Stops, (start, end): ([Real; 2], [Real; 2])) -> Result<Gradient, End> {
    Ok(Gradient { stops: colors(held), mix: drawing(api, held)?, extend: held.extend, start, end })
}

/// 色の並び `held` で描くときの扱い。8 ビットでない精度の表で描いた画素は測っていない。
fn drawing(api: &'static str, held: &Stops) -> Result<Mix, End> {
    held.made.drawing().ok_or_else(|| unsupported(api, D2d1Case::UnmeasuredOptions))
}

/// 色の並び `held` の、単精度の位置と色。
///
/// # 契約
/// - 後: 持つ順の位置と色 @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn colors(held: &Stops) -> Vec<Stop> {
    let colors = held.stops.iter().map(|stop| {
        let [at, red, green, blue, alpha] = reals(*stop);
        Stop { at, color: [red, green, blue, alpha] }
    });
    colors.collect()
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
    if !plain || held.made.drawing() != Some(Mix::Encoded(Route::Same)) || held.extend != 0 || held.stops.len() != 2 {
        return Err(unsupported(api, D2d1Case::UnmeasuredText));
    }
    Ramp::spread(gradient(api, held, (*start, *end))?, look, canvas).map(Some).map_err(|case| unsupported(api, D2d1Case::from(case)))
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
            Ramp::new(gradient(api, held, (*start, *end))?, look, placed).map(Source::Ramp).map_err(|case| unsupported(api, D2d1Case::from(case)))
        }
        Thing::Radial(brush) => {
            let held = stops(dll, api, brush.stops)?;
            let circle = Circle { center: brush.center, offset: brush.offset, radius: brush.radius };
            let mix = drawing(api, held)?;
            // 色空間を変えるか透けを掛けて混ぜる円形の塗りは測っていない。
            if !matches!(mix, Mix::Encoded(Route::Same) | Mix::Linear) {
                return Err(unsupported(api, D2d1Case::UnmeasuredOptions));
            }
            let radial = Radial { stops: colors(held), mix, extend: held.extend, circle };
            Ramp::radial(radial, &brush.look, placed.0).map(Source::Ramp).map_err(|case| unsupported(api, D2d1Case::from(case)))
        }
        Thing::BitmapBrush(held) => super::brush::bitmap::ink(dll, api, held, placed),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) => Err(stranger(api)),
    }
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

/// 描画先 `this` の溜めた命令を画素にする。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `NotObject`
/// - 後: 描く先のビットマップの今の画素に、溜めた命令を順に描く。描く先の無い文脈は命令を溜めない @test(sake::guests d2dorder::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ビットマップを書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<(), End>)]
pub(super) fn settle(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<(), End> {
    let Some(bitmap) = super::target::target(ctx.dll(), api, this)?.place.bitmap() else { return Ok(()) };
    let shared = match thing(ctx.dll(), api, bitmap)?.1 {
        Thing::Shared(shared) => Some(*shared),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Layer(_) => None,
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
