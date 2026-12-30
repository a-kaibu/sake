//! 描く方法 (Clear、FillRectangle、DrawBitmap、切り抜き) と、描いた物をウィンドウへ見せる仕事。
//!
//! 誤りは返さず、初めの一つを [`super::scene::Scene`] が覚える。

use sake_vector::color::Route;
use sake_vector::ramp::Mix;
use super::D2d1;
use sake_d2d1_core::paints::{self, canvas_of, queued};
use super::blend;
use super::brush::{Linear, Stops, held_stops};
use super::factory::reals;
use super::object::{Thing, owned, thing};
use super::paint::{Canvas, Placed, Source};
use super::queue::{Queue, Step};
use super::ramp::{Circle, Gradient, Radial, Ramp, Stop};
use super::target::{change, target};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;

pub(super) mod blit;
mod images;
pub(super) use images::{spread, draw_bitmap, draw_interpolated_bitmap};

/// D2DERR_BITMAP_BOUND_AS_TARGET。
pub(super) const BOUND_AS_TARGET: u32 = 0x8899_0025;

/// 最後の引き方 (D2D1_BITMAP_INTERPOLATION_MODE_LINEAR)。
pub(super) const LAST_SAMPLING: u32 = 1;

/// [`sake_d2d1_core::paints::ready`] の、断る使い方を方法 `api` の誤りにする形。
///
/// # 契約
/// - 拒む: [`sake_d2d1_core::paints::ready`] の断る使い方
/// - 後: その答え @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先に誤りを覚える
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Option<u32>) -> Result<bool, End>)]
pub(super) fn ready(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, used: Option<u32>) -> Result<bool, End> {
    paints::ready(ctx.dll_mut(), this, used).map_err(|case| unsupported(api, case))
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
    let canvas = canvas_of(ctx.dll_mut(), this).map_err(|case| unsupported(api, case))?;
    let steps = plan(ctx.dll(), canvas)?;
    queued(ctx.dll_mut(), this, steps).map_err(|case| unsupported(api, case))?;
    Ok(Reply::Return(0))
}

/// 色の並び `held` と線のグラデーション。
///
/// # 契約
/// - 後: 並びの位置と色を単精度にした値 @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn gradient(held: &Stops, (start, end): ([Real; 2], [Real; 2])) -> Result<Gradient, D2d1Case> {
    Ok(Gradient { stops: colors(held), mix: drawing(held)?, extend: held.extend, start, end })
}

/// 色の並び `held` で描くときの扱い。8 ビットでない精度の表で描いた画素は測っていない。
fn drawing(held: &Stops) -> Result<Mix, D2d1Case> {
    held.made.drawing().ok_or(D2d1Case::UnmeasuredOptions)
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
pub(super) fn gradient_ink(dll: &D2d1, brush: u32, canvas: &Canvas) -> Result<Option<Ramp>, D2d1Case> {
    let Thing::Linear(Linear { look, start, end, stops: held }) = owned(dll, brush)?.1 else { return Ok(None) };
    let held = held_stops(dll, *held)?;
    let plain = look.opacity.equals(Real::ONE) && look.matrix == sake_vector::matrix::IDENTITY && canvas.matrix == sake_vector::matrix::IDENTITY;
    // D2D1_EXTEND_MODE_CLAMP と D2D1_GAMMA_2_2 の二色の並びだけを測った。
    if !plain || held.made.drawing() != Some(Mix::Encoded(Route::Same)) || held.extend != 0 || held.stops.len() != 2 {
        return Err(D2d1Case::UnmeasuredText);
    }
    Ramp::spread(gradient(held, (*start, *end))?, look, canvas).map(Some).map_err(D2d1Case::from)
}

/// ブラシ `brush` で、`canvas` の `placed` を塗る色。
///
/// # 契約
/// - 拒む: ブラシのポインタでなければ `NotObject`、[`Ramp::new`] の断る使い方
/// - 後: 濃さを掛けた単色か、グラデーションの色 @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn ink(dll: &D2d1, brush: u32, placed: (&Canvas, &Placed)) -> Result<Source, D2d1Case> {
    match owned(dll, brush)?.1 {
        Thing::Solid(solid) => Ok(Source::Solid(blend::solid(solid.color, solid.look.opacity))),
        Thing::Linear(Linear { look, start, end, stops: held }) => {
            let held = held_stops(dll, *held)?;
            Ramp::new(gradient(held, (*start, *end))?, look, placed).map(Source::Ramp).map_err(D2d1Case::from)
        }
        Thing::Radial(brush) => {
            let held = held_stops(dll, brush.stops)?;
            let circle = Circle { center: brush.center, offset: brush.offset, radius: brush.radius };
            let mix = drawing(held)?;
            // 色空間を変えるか透けを掛けて混ぜる円形の塗りは測っていない。
            if !matches!(mix, Mix::Encoded(Route::Same) | Mix::Linear) {
                return Err(D2d1Case::UnmeasuredOptions);
            }
            let radial = Radial { stops: colors(held), mix, extend: held.extend, circle };
            Ramp::radial(radial, &brush.look, placed.0).map(Source::Ramp).map_err(D2d1Case::from)
        }
        Thing::BitmapBrush(held) => super::brush::bitmap::ink(dll, held, placed),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) => Err(D2d1Case::NotObject),
    }
}

/// 置き方 `placed` をブラシ `brush` で塗る命令の並び。
///
/// # 契約
/// - 拒む: [`ink`] の断るブラシ
/// - 後: 置き方ごとの塗る命令 @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(super) fn inked(dll: &D2d1, brush: u32, (canvas, placed): (&Canvas, impl IntoIterator<Item = Placed>)) -> Result<Vec<Step>, D2d1Case> {
    let mut steps = Vec::new();
    for placed in placed {
        let source = ink(dll, brush, (canvas, &placed))?;
        steps.push(Step::Fill(placed, Box::new(source)));
    }
    Ok(steps)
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
