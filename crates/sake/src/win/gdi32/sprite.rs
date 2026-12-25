//! 視覚スタイルの小さい絵を DC の地に重ねる (uxtheme の DrawThemeBackground)。
//!
//! 日本語版 Windows 実機 (808、guest/themebtn.ja-golden) の白・黒・灰の地の全ての画素が、先に不透明度を掛けた絵の画素に、地の画素の
//! (255 - 不透明度) / 255 倍を最も近い数に丸めて足したもの。上の 8 ビットも同じに混ぜる。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;

use super::Gdi;
use super::draw::{Target, draw_target, paint};
use super::surface::{Area, Depth};

/// 絵の一辺。
pub(in crate::win) const SIDE: usize = 13;
/// 上の行から、先に不透明度を掛けた 0xAARRGGBB の画素。
pub(in crate::win) type Sprite = [[u32; SIDE]; SIDE];

/// 先に不透明度を掛けた画素 `source` を、地の画素 `ground` に重ねた画素 (どちらも 8 ビットの四つの成分)。
///
/// # 契約
/// - 後: 成分ごとの [`component`] @kani(gdi_sprite_over) @test(sake::wizard themebtn_matches_japanese_windows)
///
/// 篩型で絞らない: 画素はどの値でも (飽和する)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> u32)]
const fn over(source: u32, ground: u32) -> u32 {
    let [blue, green, red, alpha] = source.to_le_bytes();
    let [under_blue, under_green, under_red, under_alpha] = ground.to_le_bytes();
    u32::from_le_bytes([component(blue, under_blue, alpha), component(green, under_green, alpha), component(red, under_red, alpha), component(alpha, under_alpha, alpha)])
}

/// [`over`] の成分一つ (`alpha` は重ねる画素の不透明度)。
///
/// # 契約
/// - 後: `source` に、`ground` × (255 - `alpha`) を 255 で割った最も近い数を足した値。255 で止まる @kani(gdi_sprite_over)
///
/// 篩型で絞らない: 成分はどの値でも (飽和する)
#[must_use]
#[flux_rs::spec(fn(u8, u8, u8) -> u8)]
const fn component(source: u8, ground: u8, alpha: u8) -> u8 {
    // 255 で割った最も近い数は、x = 積 + 128 の (x + x / 256) / 256。
    let [low, high] = u16::from_le_bytes([ground, 0]).wrapping_mul(u16::from_le_bytes([u8::MAX.wrapping_sub(alpha), 0])).wrapping_add(128).to_le_bytes();
    let (_, carried) = low.overflowing_add(high);
    source.saturating_add(if carried { high.saturating_add(1) } else { high })
}

/// 絵 `sprite` を、DC `dc` の論理の点 `(left, top)` から、論理の矩形 `clip` があればその中だけに重ねる。
///
/// # 契約
/// - 拒む: DC でない、32 ビットでない面、画素を読み書きできなければ `End`
/// - 後: 切り抜きの中の画素が [`over`] の値 @test(sake::wizard themebtn_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の部分を書いた後で止まる
///
/// 篩型で絞らない: 座標はどの値でも (切り抜く)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i32, i32), Option<[i32; 4]>, &Sprite) -> Result<(), End>)]
pub(in crate::win) fn draw(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, (left, top): (i32, i32), clip: Option<[i32; 4]>, sprite: &Sprite) -> Result<(), End> {
    let target = draw_target(ctx, api, dc)?;
    if target.pixels.layout().depth() != Depth::Rgb32 {
        return Err(unsupported(api, Gdi32Case::SpriteDepth));
    }
    let shift = target.dc.shift(api)?;
    let (left, top) = shift.point(left, top);
    let mut area = Area::at(left, top, 13, 13);
    if let Some([left, top, right, bottom]) = clip {
        let ((left, top), (right, bottom)) = (shift.point(left, top), shift.point(right, bottom));
        area = area.intersect(Area { left, top, right, bottom });
    }
    lay(ctx, &target, (left, top), area, sprite)
}

/// 装置の点 `(left, top)` に置く絵の、装置の矩形 `area` の中を重ねる。
///
/// # 契約
/// - 拒む: 画素を読み書きできなければ `End`
/// - 後: 切り抜きと `area` の中の画素が [`over`] の値 @test(sake::wizard themebtn_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の部分を書いた後で止まる
///
/// 篩型で絞らない: 座標はどの値でも (切り抜く)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, (i64, i64), Area, &Sprite) -> Result<(), End>)]
fn lay(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, (left, top): (i64, i64), area: Area, sprite: &Sprite) -> Result<(), End> {
    let outside = || crate::win::state("絵の外の画素");
    for part in target.clip.intersect(area).areas() {
        paint(ctx, &target.pixels, *part, |x, y, old| {
            let row = usize::try_from(i64::from(y).wrapping_sub(top)).ok().and_then(|row| sprite.get(row)).ok_or_else(outside)?;
            let pixel = usize::try_from(i64::from(x).wrapping_sub(left)).ok().and_then(|column| row.get(column)).ok_or_else(outside)?;
            Ok(over(*pixel, old))
        })?;
    }
    Ok(())
}
