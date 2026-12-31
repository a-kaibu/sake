//! 描いた画素を、描画先の外 (ウィンドウか DC) に見せる。

use sake_vector::picture::Extend;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_geom::Point;
use sake_vector::real::Real;

use super::D2d1;
use super::cases::D2d1Case;
use sake_d2d1_core::paints::spread;
use super::paint::Canvas;
use super::picture::Drawing;
use super::form::{BGRA, Format, IGNORED, count};
use super::image::{Area, Image};
use super::target::{Place, target};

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
        Place::Bitmap(_) | Place::Context | Place::Recording(_) | Place::Bound(_) | Place::Wic { .. } => return Ok(()),
    };
    let Some(bitmap) = super::target::target(ctx.dll(), api, this)?.place.bitmap() else { return Ok(()) };
    let image = &super::bitmap::bitmap(ctx.dll(), api, bitmap)?.image;
    let client = super::needs::client_size(ctx, hwnd).ok_or(unsupported(api, D2d1Case::LostWindow))?;
    let (hwnd, pixels) = (hwnd, shown(image, client).map_err(|case| unsupported(api, case))?);
    if let Some(pixels) = pixels {
        super::needs::show_on_window(ctx, hwnd, pixels)?;
    }
    Ok(())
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
    let drawing = Drawing { image: image.clone(), scale: [one, one], opacity: one, linear: true, opaque: true, extend: [Extend::Clamp; 2] };
    if let Some((placed, source)) = spread(&canvas, drawing, Some([Real::ZERO, Real::ZERO, width, height]), None)? {
        placed.fill(&mut stretched, &source);
    }
    Ok(Some(bytes(&stretched)))
}
