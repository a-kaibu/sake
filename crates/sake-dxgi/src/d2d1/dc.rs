//! DC の描画先 (ID2D1DCRenderTarget)。BindDC した DC の長方形を BeginDraw で描く画素に写し、描いた画素を EndDraw で DC に戻す (guest/d2ddc.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Hdc};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake_d2d1_core::dc::{Shared, Side, bound, overlap};
use sake_geom::{Point, Rect};

use super::D2d1;
use super::bitmap::Bitmap;
use super::cases::D2d1Case;
use super::device::Device;
use super::factory::{DPI, E_INVALIDARG, reals, refuse};
use super::form::{self, LARGEST};
use super::image::Image;
use super::needs;
use super::object::{Object, Thing, create, given, release, stranger};
use super::scene::WRONG_STATE;
use super::target::{Place, Target, change, render_properties, renew, target};

/// ID2D1Factory::CreateDCRenderTarget。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地か、測っていない形式なら `End`
/// - 後: 何も結び付けていない描画先を作って S_OK。記述の番号か一インチの点の数の誤りは E_INVALIDARG、形式の誤りは [`form::dc_format`] で、どれも NULL を書く @test(sake::guests d2ddc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_dc_render_target(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateDCRenderTarget";
    super::factory::factory(ctx.dll(), API, this.0)?;
    given(API, &[properties, out])?;
    let [kind, code, alpha, across, down, usage, level] = match render_properties(ctx, properties)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    let Some(dots) = form::dots(reals([across, down]), [DPI; 2]).filter(|_| form::known_window(form::Window { kind, usage, level, present: 0 })) else {
        return refuse(ctx, API, out, E_INVALIDARG);
    };
    let format = match form::dc_format(form::Requested { code, alpha }).map_err(|case| unsupported(API, D2d1Case::from(case)))? {
        Ok(format) => format,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    let device = create(ctx, API, Object::Device(Device::new(this.0, None)))?;
    let place = Place::Dc { kind, dc: 0, origin: [0, 0], bitmap: 0 };
    let made = Target::new(this.0, place, ([0, 0], format), dots);
    let addr = create(ctx, API, Object::Owned(device, Thing::Target(Box::new(made))))?;
    release(ctx, (ComObject(device),))?;
    Ok(Reply::after(ctx.write_or_raise(out, &addr.to_le_bytes())?, Reply::Return(S_OK)))
}

/// ID2D1DCRenderTarget::BindDC。
///
/// # 契約
/// - 拒む: DC の描画先のポインタでないか、DC でない番号か、画素を持てない大きさなら `End`
/// - 後: NULL の DC は E_INVALIDARG、描いている間は D2DERR_WRONG_STATE。他は DC と長方形を覚え、長方形の大きさの新しい画素を持って S_OK @test(sake::guests d2ddc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Hdc, Va)) -> Result<Reply, End>)]
pub(super) fn bind_dc(ctx: &mut Ctx<'_, '_, D2d1>, (this, dc, rect): (ComObject, Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DCRenderTarget::BindDC";
    let held = target(ctx.dll(), API, this.0)?;
    if !matches!(held.place, Place::Dc { .. }) {
        return Err(stranger(API));
    }
    let (format, dots, drawing) = (held.format, held.dots, held.scene.drawing());
    let dc = dc.0;
    if dc == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let words = match ctx.read_or_raise::<[u32; 4]>(rect)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    if drawing {
        return Ok(Reply::Return(WRONG_STATE));
    }
    if !needs::is_dc(ctx, dc) {
        return Err(unsupported(API, D2d1Case::UnmeasuredTarget));
    }
    let [left, top, right, bottom] = words.map(u32::cast_signed);
    let area = bound(Rect { left, top, right, bottom });
    let sides = [area.pixels.width, area.pixels.height];
    if sides.iter().any(|side| *side > LARGEST) {
        return Err(unsupported(API, D2d1Case::HugeImage));
    }
    // 透けを見ない描画先も、描く画素の透けは DC の画素の透けに掛けて重ねる (guest/d2ddc.golden の filled)。
    let drawn = form::Format { alpha: form::PREMULTIPLIED, ..format };
    let image = Image::new(sides, drawn).ok_or(unsupported(API, D2d1Case::HugeImage))?;
    let held = change(ctx, API, this.0)?;
    held.pixels = sides;
    let Place::Dc { dc: bound_dc, origin, .. } = &mut held.place else { return Err(stranger(API)) };
    (*bound_dc, *origin) = (dc, [area.origin.x, area.origin.y]);
    renew(ctx, API, this.0, Bitmap::plain(image, dots))?;
    Ok(Reply::Return(S_OK))
}

/// 描画先 `this` が DC を結び付けた DC の描画先なら、DC、描いた画素のビットマップ、DC の画素との重なり。
fn shared(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<Option<(u32, u32, Shared)>, End> {
    let held = target(ctx.dll(), api, this)?;
    let Place::Dc { dc, origin: [left, top], bitmap, .. } = held.place else { return Ok(None) };
    if dc == 0 {
        return Ok(None);
    }
    let [width, height] = held.pixels;
    let Point { x, y } = needs::dc_shift(ctx, api, dc)?;
    let size = needs::dc_size(ctx, api, dc)?;
    let across = overlap(Side { origin: left, moved: x, length: width, surface: size.width });
    let down = overlap(Side { origin: top, moved: y, length: height, surface: size.height });
    Ok(Some((dc, bitmap, Shared { across, down, width: size.width })))
}

/// DC の描画先 `this` の描く画素に、結び付けた DC の画素を写す。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、32 ビットの色でない DC か、平行移動でない座標の DC なら `End`
/// - 後: 重なる画素が DC の画素になる。DC の描画先でなければ何もしない @test(sake::guests d2ddc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<(), End>)]
pub(super) fn load(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<(), End> {
    let Some((dc, bitmap, shared)) = shared(ctx, api, this)? else { return Ok(()) };
    if shared.is_empty() {
        return Ok(());
    }
    let values = needs::read_dc(ctx, api, dc, shared.rows())?;
    shared.load(&mut super::bitmap::change(ctx, api, bitmap)?.image, &values);
    Ok(())
}

/// DC の描画先 `this` の描いた画素を、結び付けた DC の、切り抜きの中に戻す。
///
/// # 契約
/// - 拒む: [`load`] の拒むもの
/// - 後: DC の切り抜きの中の、重なる画素が描いた画素になる @test(sake::guests d2ddc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC の画素を書き換えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<(), End>)]
pub(super) fn store(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<(), End> {
    let Some((dc, bitmap, shared)) = shared(ctx, api, this)? else { return Ok(()) };
    if shared.is_empty() {
        return Ok(());
    }
    let mut values = needs::read_dc(ctx, api, dc, shared.rows())?;
    let clips = needs::dc_clip(ctx, api, dc)?;
    shared.store(&super::bitmap::bitmap(ctx.dll(), api, bitmap)?.image, &mut values, &clips);
    needs::write_dc(ctx, api, dc, shared.rows(), &values)
}
