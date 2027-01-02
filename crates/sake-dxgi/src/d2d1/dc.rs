//! DC の描画先 (ID2D1DCRenderTarget)。BindDC した DC の長方形を BeginDraw で描く画素に写し、描いた画素を EndDraw で DC に戻す (guest/d2ddc.golden)。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake_d2d1_core::dc::{Shared, Side, overlap};
use sake_geom::Point;

use super::D2d1;
use super::needs;
use super::target::{Place, target};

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
    shared.load(super::bitmap::pixels_mut(ctx, api, bitmap)?, &values);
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
    let held = super::bitmap::bitmap(ctx.dll(), api, bitmap)?;
    let image = super::bitmap::pixels_of(ctx.dll(), held).map_err(|_| super::object::stranger(api))?;
    shared.store(image, &mut values, &clips);
    needs::write_dc(ctx, api, dc, shared.rows(), &values)
}
