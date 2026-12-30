//! DC の描画先が gdi32 に頼むこと。

use core::ops::Range;

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_gdi32::draw::{Lent, Sheet};
use sake_gdi32::{Gdi, Hgdi};
use sake_geom::{Point, Rect, Size};

use super::super::D2d1;
use crate::d2d1::cases::D2d1Case;

/// `dc` が DC か。
///
/// # 契約
/// - 後: gdi32 の DC なら `true` @test(sake::guests d2ddc::the_default_host_matches_windows)
pub(in crate::d2d1) fn is_dc(ctx: &Ctx<'_, '_, D2d1>, dc: u32) -> bool {
    ctx.under().gdi.dc_ref(Hgdi(dc)).is_some()
}

/// DC `dc` の論理の座標から装置の座標への平行移動。
///
/// # 契約
/// - 拒む: DC でないか、平行移動でない座標か、向きを変えた DC は `UnmeasuredTarget`
/// - 後: 足す量 @test(sake::guests d2ddc::the_default_host_matches_windows)
pub(in crate::d2d1) fn dc_shift(ctx: &Ctx<'_, '_, D2d1>, api: &'static str, dc: u32) -> Result<Point<i64>, End> {
    let state = ctx.under().gdi.dc_ref(Hgdi(dc)).filter(|state| state.attributes.layout() == 0);
    state.and_then(|state| state.place().map().shift()).ok_or(unsupported(api, D2d1Case::UnmeasuredTarget))
}

/// DC `dc` の描く画素を借りる。
///
/// # 契約
/// - 拒む: gdi32 が描けない DC と、32 ビットの色でない面は `End`
/// - 後: 画素と塗ってよい所 @test(sake::guests d2ddc::the_default_host_matches_windows)
fn lent(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, dc: u32) -> Result<Lent, End> {
    let lent = sake_gdi32::draw::lend(&ctx.on::<Gdi>(), api, Sheet::Dc(Hgdi(dc)))?;
    if lent.colored() { Ok(lent) } else { Err(unsupported(api, D2d1Case::UnmeasuredTarget)) }
}

/// DC `dc` の面の大きさ。
///
/// # 契約
/// - 拒む: [`lent`] の拒むもの
/// - 後: 面の幅と高さ @test(sake::guests d2ddc::the_default_host_matches_windows)
pub(in crate::d2d1) fn dc_size(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, dc: u32) -> Result<Size<u32>, End> {
    let sheet = Sheet::Dc(Hgdi(dc));
    sake_gdi32::draw::lend(&ctx.on::<Gdi>(), api, sheet).map(|lent| lent.size())
}

/// DC `dc` の塗ってよい所の、左、上、右、下。
///
/// # 契約
/// - 拒む: [`lent`] の拒むもの
/// - 後: 重ならない長方形 @test(sake::guests d2ddc::the_default_host_matches_windows)
pub(in crate::d2d1) fn dc_clip(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, dc: u32) -> Result<Vec<Rect<i64>>, End> {
    let lent = lent(ctx, api, dc)?;
    Ok(lent.clip().iter().map(|area| Rect { left: area.left, top: area.top, right: area.right, bottom: area.bottom }).collect())
}

/// DC `dc` の面の行 `rows` の画素。
///
/// # 契約
/// - 拒む: [`lent`] と [`Lent::read`] の拒むもの
/// - 後: 幅 × 行の数の画素の値 @test(sake::guests d2ddc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(in crate::d2d1) fn read_dc(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, dc: u32, rows: Range<u32>) -> Result<Vec<u32>, End> {
    let lent = lent(ctx, api, dc)?;
    sake_gdi32::draw::read_lent(&mut ctx.on::<Gdi>(), &lent, rows)
}

/// DC `dc` の面の行 `rows` を `values` にする。
///
/// # 契約
/// - 拒む: [`lent`] と [`Lent::write`] の拒むもの
/// - 後: [`Lent::write`] の結果 @test(sake::guests d2ddc::the_default_host_matches_windows)
pub(in crate::d2d1) fn write_dc(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, dc: u32, rows: Range<u32>, values: &[u32]) -> Result<(), End> {
    let lent = lent(ctx, api, dc)?;
    sake_gdi32::draw::write_lent(&mut ctx.on::<Gdi>(), &lent, rows, values)
}
