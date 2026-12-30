//! 視覚スタイルの小さい絵を DC の地に重ねる (uxtheme の DrawThemeBackground)。重ねる計算は `sake_gdi32_core::sprite`。

use sake_raster::geom::Point;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake_gdi32_core::sprite::{Layers, over};
pub use sake_gdi32_core::sprite::{Picture, SIDE, Sliced, Sprite};

use super::Gdi;
use super::draw::{Target, paint};
use super::surface::{Area, Depth, Rgb};

/// 絵 `picture` を、描く面 `target` の装置の矩形 `area` の左上から、高さを矩形に合わせて重ねる。
///
/// # 契約
/// - 拒む: 32 ビットでない面、幅の無い絵、画素を読み書きできなければ `End`
/// - 後: 切り抜きの中の、絵の下の画素が [`over`] の値 @test(sake::guests japan::themebtn::the_japanese_host_matches_windows) @test(sake::guests japan::themebar::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の部分を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, Picture) -> Result<(), End>)]
pub(super) fn lay(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, picture: Picture) -> Result<(), End> {
    cover(ctx, api, target, area, |on| picture.under(area, on))
}

/// 絵 `sliced` を、描く面 `target` の装置の矩形 `area` に、縁を残して幅を合わせ、薄めて重ねる。
///
/// # 契約
/// - 拒む: 32 ビットでない面、矩形より低い絵、画素を読み書きできなければ `End`
/// - 後: 切り抜きの中の矩形の画素が、[`column`] の列の画素を [`faded`] で薄めて [`over`] で重ねた値 @test(sake::guests japan::wizrange::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の部分を書いた後で止まる
pub(super) fn slice(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, sliced: Sliced) -> Result<(), End> {
    cover(ctx, api, target, area, |on| sliced.under(area, on))
}

/// 描く面 `target` の装置の矩形 `area` に、不透明度を先に掛けた画素 `pixel` を重ねる。
///
/// # 契約
/// - 拒む: 32 ビットでない面、画素を読み書きできなければ `End`
/// - 後: 切り抜きの中の矩形の画素が [`over`] の値 @test(sake::guests toolbarshow6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の部分を書いた後で止まる
pub(super) fn veil(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, pixel: u32) -> Result<(), End> {
    cover(ctx, api, target, area, |_| Some(pixel))
}

/// 描く面 `target` の装置の矩形 `area` に、装置の画素の位置の画素を返す `pixel` を重ねる。
///
/// # 契約
/// - 拒む: 32 ビットでない面、`pixel` が矩形の中の画素を返さないか、画素を読み書きできなければ `End`
/// - 後: 切り抜きの中の矩形の画素が [`over`] の値 @test(sake::guests japan::themebtn::the_japanese_host_matches_windows) @test(sake::guests japan::wizrange::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の部分を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, F) -> Result<(), End>)]
fn cover<F: Fn(Point<u32>) -> Option<u32>>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, pixel: F) -> Result<(), End> {
    if target.pixels.layout().depth() != Depth::Rgb32 {
        return Err(unsupported(api, Gdi32Case::SpriteDepth));
    }
    for part in target.clip.intersect(area).areas() {
        paint(ctx, &target.pixels, *part, |x, y, old| {
            let pixel = pixel(Point { x, y }).ok_or_else(|| sake::win::state("絵の外の画素"))?;
            Ok(over(Layers { source: pixel, ground: old }))
        })?;
    }
    Ok(())
}

/// 描く面 `target` の装置の矩形 `area` を、不透明な色 `color` にする。
///
/// # 契約
/// - 拒む: 32 ビットでない面、画素を読み書きできなければ `End`
/// - 後: 切り抜きの中の矩形の画素が、上の 8 ビットが 0xFF の `color` @test(sake::guests japan::themebar::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の部分を書いた後で止まる
pub(super) fn flat(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, color: Rgb) -> Result<(), End> {
    if target.pixels.layout().depth() != Depth::Rgb32 {
        return Err(unsupported(api, Gdi32Case::SpriteDepth));
    }
    let pixel = u32::from_be_bytes([u8::MAX, color.red, color.green, color.blue]);
    for part in target.clip.intersect(area).areas() {
        paint(ctx, &target.pixels, *part, |_, _, _| Ok(pixel))?;
    }
    Ok(())
}
