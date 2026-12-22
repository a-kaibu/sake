//! 描く方法 (Clear、FillRectangle、DrawBitmap、切り抜き) と、描いた物をウィンドウへ見せる仕事。
//!
//! 誤りは返さず、初めの一つを [`super::scene::Scene`] が覚える。

use super::D2d1;
use super::blend;
use super::brush::{Linear, stops};
use super::factory::{E_INVALIDARG, reals};
use super::form::{BGRA, Format, IGNORED, count};
use super::image::{Area, Image};
use super::object::{Thing, given, stranger, thing};
use super::paint::{Canvas, Clip, Placed, Source};
use super::picture::Drawing;
use super::ramp::{Ramp, Stop};
use super::target::{Place, Target, WRONG_DOMAIN, change, optional, target};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D2d1Case;
use crate::win::ctx::Ctx;
use crate::win::real::Real;

/// D2DERR_BITMAP_BOUND_AS_TARGET。
const BOUND_AS_TARGET: u32 = 0x8899_0025;
/// 最後の引き方 (D2D1_BITMAP_INTERPOLATION_MODE_LINEAR)。
const LAST_SAMPLING: u32 = 1;

/// 描画先 `this` が、物 `used` を使って描いてよいか。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、`used` が装置の物でなければ `NotObject`
/// - 後: 描いている間でなければ D2DERR_WRONG_STATE、`used` が他の装置の物なら D2DERR_WRONG_RESOURCE_DOMAIN を覚えて `false` @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Option<u32>) -> Result<bool, End>)]
fn ready(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, used: Option<u32>) -> Result<bool, End> {
    let device = thing(ctx.dll(), api, this)?.0;
    let foreign = match used {
        Some(used) => thing(ctx.dll(), api, used)?.0 != device,
        None => false,
    };
    let Target { scene, state, .. } = change(ctx, api, this)?;
    let ready = scene.draws(state.tags);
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    fn record(&mut self, code: u32) {
        self.scene.record(code, self.state.tags);
    }

    /// 描く決まりと、`image` の画素。
    ///
    /// # 契約
    /// - 後: 積んだ切り抜きの中に、今の変換と滑らかさで描く @test(sake::guests d2dpaint::the_default_host_matches_windows)
    /// - 変える: image
    fn canvas<'i>(&self, image: &'i mut Image) -> Canvas<'i> {
        let area = self.scene.clips().last().map_or(Area::whole(image.pixels()), Clip::area);
        Canvas { area, matrix: super::cover::device(reals(self.state.matrix), self.dots), smooth: self.state.smoothing == 0, image }
    }
}

/// 描画先 `this` の画素に `draw` で描く。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `NotObject`、色を 1 バイトずつ持たない描画先は `UnpaintedFormat`、`draw` の断った使い方なら `End`
/// - 後: `draw` の描いた画素を持つ @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `draw` が途中まで描く
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<D2d1>, &str, u32, F) -> Result<Reply, End>)]
fn paint<F: FnOnce(&D2d1, &mut Canvas<'_>) -> Result<(), End>>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, draw: F) -> Result<Reply, End> {
    if target(ctx.dll(), api, this)?.image.format().order().is_none() {
        return Err(unsupported(api, D2d1Case::UnpaintedFormat));
    }
    let mut image = change(ctx, api, this)?.image.take();
    let dll = ctx.dll();
    let drawn = draw(dll, &mut target(dll, api, this)?.canvas(&mut image));
    change(ctx, api, this)?.image = image;
    drawn.map(|()| Reply::Return(0))
}

/// ID2D1RenderTarget::Clear。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 切り抜きの中を、変換を見ずに色で塗り替える。NULL の色は透けた黒で、透けを見ない描画先では透けを 1 とする @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn clear(ctx: &mut Ctx<'_, '_, D2d1>, (this, color): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::Clear";
    let [red, green, blue, alpha] = match optional::<4>(ctx, color)? {
        Ok(color) => reals(color.unwrap_or([0; 4])),
        Err(raised) => return Ok(raised),
    };
    if !ready(ctx, API, this, None)? {
        return Ok(Reply::Return(0));
    }
    paint(ctx, API, this, |_, canvas| {
        let alpha = if canvas.image.format().alpha == IGNORED { Real::ONE } else { alpha };
        canvas.clear(blend::solid([red, green, blue, alpha], Real::ONE));
        Ok(())
    })
}

/// ブラシ `brush` で、`canvas` の `placed` を塗る色。
///
/// # 契約
/// - 拒む: ブラシのポインタでなければ `NotObject`、[`Ramp::new`] の断る使い方
/// - 後: 濃さを掛けた単色か、グラデーションの色 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&D2d1, &str, u32, (&Canvas, &Placed)) -> Result<Source, End>)]
fn ink(dll: &D2d1, api: &'static str, brush: u32, placed: (&Canvas<'_>, &Placed)) -> Result<Source<'static>, End> {
    match thing(dll, api, brush)?.1 {
        Thing::Solid(solid) => Ok(Source::Solid(blend::solid(solid.color, solid.look.opacity))),
        Thing::Linear(Linear { look, start, end, stops: held }) => {
            let held = stops(dll, api, *held)?;
            let colors = held.stops.iter().map(|stop| {
                let [at, red, green, blue, alpha] = reals(*stop);
                Stop { at, color: [red, green, blue, alpha] }
            });
            Ramp::new((colors.collect(), held.gamma, held.extend), (*start, *end), look, placed).map(Source::Ramp).map_err(|case| unsupported(api, case))
        }
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Stops(_) => Err(stranger(api)),
    }
}

/// 描画先 `this` に、物 `used` で描く長方形の番地 `rect` を読む。
///
/// # 契約
/// - 拒む: 描画先か `used` のポインタでないか、NULL の長方形なら `End`
/// - 後: 描いてよければ長方形、[`ready`] が断れば `None`、触れられなければ access violation の答え @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, (u32, Va), Option<u32>) -> Result<Result<Option<[Real; 4]>, Reply>, End>)]
fn drawn_rect(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, rect): (u32, Va), used: Option<u32>) -> Result<Result<Option<[Real; 4]>, Reply>, End> {
    given(api, &[rect])?;
    let rect = match ctx.read_or_raise::<[u32; 4]>(rect)? {
        Ok(rect) => reals(rect),
        Err(raised) => return Ok(Err(raised)),
    };
    Ok(Ok(if ready(ctx, api, this, used)? { Some(rect) } else { None }))
}

/// ID2D1RenderTarget::FillRectangle。
///
/// # 契約
/// - 拒む: 描画先かブラシのポインタでないか、NULL の長方形か、斜めの変換なら `End`
/// - 後: 変換した長方形をブラシの色で塗る。数が一つでも有限でなければ何も描かない @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va, u32)) -> Result<Reply, End>)]
pub(super) fn fill_rectangle(ctx: &mut Ctx<'_, '_, D2d1>, (this, rect, brush): (u32, Va, u32)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::FillRectangle";
    let rect = match drawn_rect(ctx, API, (this, rect), Some(brush))? {
        Ok(Some(rect)) => rect,
        Ok(None) => return Ok(Reply::Return(0)),
        Err(raised) => return Ok(raised),
    };
    paint(ctx, API, this, |dll, canvas| {
        if let Some(placed) = canvas.place(rect).map_err(|case| unsupported(API, case))? {
            let source = ink(dll, API, brush, (canvas, &placed))?;
            canvas.fill(&placed, &source);
        }
        Ok(())
    })
}

/// ビットマップ `drawing` の範囲 `source` を、`canvas` の `place` に描く。
///
/// # 契約
/// - 拒む: 斜めの変換か、固定小数点で引けない位置か、色を 1 バイトずつ持たない形式
/// - 後: 引いた色を、長方形を塗るのと同じ縁で重ねる @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: canvas
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Canvas, Drawing, Option<[Real; 4]>, Option<[Real; 4]>) -> Result<(), D2d1Case>)]
fn spread(canvas: &mut Canvas<'_>, drawing: Drawing<'_>, place: Option<[Real; 4]>, source: Option<[Real; 4]>) -> Result<(), D2d1Case> {
    let Some(taken) = drawing.taken(place, source) else { return Ok(()) };
    let Some(placed) = canvas.place(taken.place)? else { return Ok(()) };
    if let Some(picture) = drawing.picture(canvas, &placed, &taken)? {
        canvas.fill(&placed, &Source::Picture(picture));
    }
    Ok(())
}

/// ID2D1RenderTarget::DrawBitmap。
///
/// # 契約
/// - 拒む: 描画先かビットマップのポインタでないか、斜めの変換か、色を 1 バイトずつ持たない形式なら `End`
/// - 後: ビットマップの範囲を長方形に伸ばして描く。知らない引き方は E_INVALIDARG、描く先のビットマップは D2DERR_BITMAP_BOUND_AS_TARGET を覚える @test(sake::guests d2dbitmap::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, u32, Va, Real, u32, Va)) -> Result<Reply, End>)]
pub(super) fn draw_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, bitmap, place, opacity, sampling, source): (u32, u32, Va, Real, u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawBitmap";
    let place = match optional::<4>(ctx, place)? {
        Ok(place) => place.map(reals),
        Err(raised) => return Ok(raised),
    };
    let source = match optional::<4>(ctx, source)? {
        Ok(source) => source.map(reals),
        Err(raised) => return Ok(raised),
    };
    if !ready(ctx, API, this, Some(bitmap))? {
        return Ok(Reply::Return(0));
    }
    let held = change(ctx, API, this)?;
    if sampling > LAST_SAMPLING {
        held.record(E_INVALIDARG);
        return Ok(Reply::Return(0));
    }
    if held.place == Place::Bitmap(bitmap) {
        held.record(BOUND_AS_TARGET);
        return Ok(Reply::Return(0));
    }
    paint(ctx, API, this, |dll, canvas| {
        let Thing::Bitmap(held) = thing(dll, API, bitmap)?.1 else { return Err(stranger(API)) };
        let drawing = Drawing { image: &held.image, scale: held.scale, opacity, linear: sampling == LAST_SAMPLING, opaque: false };
        spread(canvas, drawing, place, source).map_err(|case| unsupported(API, case))
    })
}

/// ID2D1RenderTarget::PushAxisAlignedClip。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の長方形か、有限でない縁なら `End`
/// - 後: 変換した長方形を囲む切り抜きを積む。知らない滑らかさは E_INVALIDARG を覚えて積まない @test(sake::guests d2dbegin::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va, u32)) -> Result<Reply, End>)]
pub(super) fn push_axis_aligned_clip(ctx: &mut Ctx<'_, '_, D2d1>, (this, rect, mode): (u32, Va, u32)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::PushAxisAlignedClip";
    let rect = match drawn_rect(ctx, API, (this, rect), None)? {
        Ok(Some(rect)) => rect,
        Ok(None) => return Ok(Reply::Return(0)),
        Err(raised) => return Ok(raised),
    };
    let held = change(ctx, API, this)?;
    if mode > super::state::LAST_SMOOTHING {
        held.record(E_INVALIDARG);
        return Ok(Reply::Return(0));
    }
    let mut image = held.image.take();
    let mut canvas = held.canvas(&mut image);
    canvas.smooth = mode == 0;
    let clip = Clip::new(&canvas, rect);
    held.image = image;
    held.scene.push(clip.map_err(|case| unsupported(API, case))?);
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::PopAxisAlignedClip。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 一番内側の切り抜きを外し、滑らかな縁の画素を積む前の画素と混ぜる。切り抜きが無ければ D2DERR_PUSH_POP_UNBALANCED を覚える @test(sake::guests d2dbegin::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32,)) -> Result<Reply, End>)]
pub(super) fn pop_axis_aligned_clip(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::PopAxisAlignedClip";
    if ready(ctx, API, this, None)? {
        let Target { scene, state, image, .. } = change(ctx, API, this)?;
        if let Some(clip) = scene.pop(state.tags) {
            clip.finish(image, scene.clips().last());
        }
    }
    Ok(Reply::Return(0))
}

/// 描いた画素 `image` を、大きさ `client` のクライアント領域に見せる画素 (青、緑、赤、0)。
///
/// # 契約
/// - 拒む: 大き過ぎる領域は `HugeImage`
/// - 後: 描画先か領域に画素が無ければ `None` で、ウィンドウは元のまま。大きさが同じならそのまま、違えば周りの画素と混ぜて全体に伸ばす @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも
#[flux_rs::spec(fn(&Image, [u32; 2]) -> Result<Option<Vec<u8>>, D2d1Case>)]
fn shown(image: &Image, client: [u32; 2]) -> Result<Option<Vec<u8>>, D2d1Case> {
    if client.contains(&0) || image.pixels().contains(&0) {
        return Ok(None);
    }
    let bytes = |image: &Image| Area::whole(client).places().filter_map(|(x, y)| image.color(x, y)).flat_map(|[blue, green, red, _]| [blue, green, red, 0]).collect();
    if image.pixels() == client {
        return Ok(Some(bytes(image)));
    }
    let mut stretched = Image::new(client, Format { code: BGRA, alpha: IGNORED }).ok_or(D2d1Case::HugeImage)?;
    let one = Real::ONE;
    let matrix = [one, Real::ZERO, Real::ZERO, one, Real::ZERO, Real::ZERO];
    let mut canvas = Canvas { image: &mut stretched, area: Area::whole(client), matrix, smooth: true };
    let [width, height] = client.map(count);
    let drawing = Drawing { image, scale: [one, one], opacity: one, linear: true, opaque: true };
    spread(&mut canvas, drawing, Some([Real::ZERO, Real::ZERO, width, height]), None)?;
    Ok(Some(bytes(&stretched)))
}

/// 描画先 `this` の描いた物を見せる。
///
/// # 契約
/// - 拒む: ウィンドウが無くなっていれば `LostWindow`、[`shown`] の断る使い方
/// - 後: ウィンドウならクライアント領域の画素、合わせた描画先ならビットマップの画素が、描いた画素になる @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ウィンドウの面を書き換えた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<(), End>)]
pub(super) fn present(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<(), End> {
    let held = target(ctx.dll(), api, this)?;
    match held.place {
        Place::Bitmap(bitmap) => {
            let image = held.image.clone();
            super::bitmap::change(ctx, api, bitmap)?.image = image;
            Ok(())
        }
        Place::Window { hwnd, .. } => {
            let client = super::needs::client_size(ctx, hwnd).ok_or(unsupported(api, D2d1Case::LostWindow))?;
            let pixels = shown(&held.image, client).map_err(|case| unsupported(api, case))?;
            pixels.map_or(Ok(()), |pixels| super::needs::show_on_window(ctx, hwnd, pixels))
        }
    }
}
