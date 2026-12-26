//! 視覚スタイルの小さい絵を DC の地に重ねる (uxtheme の DrawThemeBackground)。
//!
//! 日本語版 Windows 実機 (808、guest/themebtn.ja-golden) の白・黒・灰の地の全ての画素が、先に不透明度を掛けた絵の画素に、地の画素の
//! (255 - 不透明度) / 255 倍を最も近い数に丸めて足したもの。上の 8 ビットも同じに混ぜる。

#[cfg(kani)]
mod proofs;

use sake_raster::geom::{Point, Size};
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;

use super::Gdi;
use super::draw::{Target, paint};
use super::surface::{Area, Depth, Rgb};

/// 絵の一辺。
pub(crate) const SIDE: usize = 13;
/// 上の行から、先に不透明度を掛けた 0xAARRGGBB の画素。
pub type Sprite = [[u32; SIDE]; SIDE];

/// 重ねる絵: 上の行から左の列から並ぶ、先に不透明度を掛けた 0xAARRGGBB の画素と、行の画素の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    /// 画素。
    pub pixels: &'static [u32],
    /// 行の画素の数。
    pub width: usize,
}

impl Picture {
    /// 一辺 [`SIDE`] の絵。
    ///
    /// # 契約
    /// - 後: `sprite` の行を上から並べた絵 @test(sake::wizard themebtn_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(&Sprite) -> Self)]
    pub const fn square(sprite: &'static Sprite) -> Picture {
        Picture { pixels: sprite.as_flattened(), width: SIDE }
    }

    /// 絵の左上から `x` 列・`y` 行の画素。
    ///
    /// # 契約
    /// - 拒む: 絵の外は `None`
    /// - 後: その画素 @test(sake::wizard themebtn_matches_japanese_windows) @test(sake::wizard themebar_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は拒む)
    #[must_use]
    #[flux_rs::spec(fn(Self, i64, i64) -> Option<u32>)]
    fn at(self, x: i64, y: i64) -> Option<u32> {
        let column = usize::try_from(x).ok().filter(|column| *column < self.width)?;
        self.pixels.get(usize::try_from(y).ok()?.checked_mul(self.width)?.checked_add(column)?).copied()
    }

    /// 絵の幅と高さ。
    ///
    /// # 契約
    /// - 拒む: 幅が 0 なら `None`
    /// - 後: 幅と、画素の数を幅で割った高さ @test(sake::wizard themebar_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (割るだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<(i64, i64)>)]
    fn size(self) -> Option<(i64, i64)> {
        i64::try_from(self.width).ok().zip(i64::try_from(self.pixels.len().checked_div(self.width)?).ok())
    }
}

/// 左右の縁を残して矩形の幅に合わせ、薄めて重ねる絵。縁の間の一列が、縁の間の全ての列になる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sliced {
    /// 絵。幅は左右の縁と間の一列。
    pub picture: Picture,
    /// 左と右の縁の幅。
    pub sides: (i64, i64),
    /// 絵の全体に掛ける不透明度 (255 で割る)。
    pub share: u8,
}

/// 左右の縁の幅が `left` と `right` の絵を幅 `width` に描いたときの、`x` 列目に来る絵の列。
///
/// # 契約
/// - 拒む: 矩形の外の列は `None`
/// - 後: 幅が縁の和より広ければ、縁は絵のまま、間は絵の `left` 列目。狭ければ幅を縁の和で分けた (左は切り捨て) それぞれの中の、列の真ん中に当たる縁の列 @kani(gdi_sliced_columns) @test(sake::wizard wizrange_matches_japanese_windows)
///
/// 篩型で絞らない: 幅と列はどの値でも (外は拒む)
#[must_use]
#[flux_rs::spec(fn((i64, i64), i64, i64) -> Option<i64>)]
const fn column((left, right): (i64, i64), width: i64, x: i64) -> Option<i64> {
    if x < 0 || x >= width {
        return None;
    }
    let sides = left.saturating_add(right);
    let share = if width >= sides { left } else { quotient(width.saturating_mul(left), sides) };
    let end = if width >= sides { width.saturating_sub(right) } else { share };
    Some(if x < share {
        middle(x, left, share)
    } else if x < end {
        left
    } else {
        left.saturating_add(1).saturating_add(middle(x.saturating_sub(end), right, width.saturating_sub(end)))
    })
}

/// `size` 列の縁を `drawn` 列に描いたときの、`x` 列目の真ん中に当たる縁の列。
///
/// # 契約
/// - 後: (2x + 1) × `size` / (2 × `drawn`) の切り捨て。`drawn` が 0 なら 0 @kani(gdi_sliced_columns)
///
/// 篩型で絞らない: 幅はどの値でも (飽和する)
#[must_use]
#[flux_rs::spec(fn(i64, i64, i64) -> i64)]
const fn middle(x: i64, size: i64, drawn: i64) -> i64 {
    quotient(x.saturating_mul(2).saturating_add(1).saturating_mul(size), drawn.saturating_mul(2))
}

/// `value` を `by` で割った数。
///
/// # 契約
/// - 後: 0 へ丸めた商。`by` が 0 なら 0 @kani(gdi_sliced_columns)
///
/// 篩型で絞らない: 値はどれでも (割れなければ 0)
#[must_use]
#[flux_rs::spec(fn(i64, i64) -> i64)]
const fn quotient(value: i64, by: i64) -> i64 {
    match value.checked_div(by) {
        Some(quotient) => quotient,
        None => 0,
    }
}

/// 先に不透明度を掛けた画素 `source` を、さらに `share` / 255 倍に薄めた画素。
///
/// # 契約
/// - 後: 四つの成分のそれぞれの、`share` / 255 倍の最も近い数 @kani(gdi_faded_pixels) @test(sake::wizard wizrange_matches_japanese_windows)
///
/// 篩型で絞らない: 画素はどの値でも (掛けて割るだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u8) -> u32)]
const fn faded(source: u32, share: u8) -> u32 {
    let [blue, green, red, alpha] = source.to_le_bytes();
    let rest = u8::MAX.wrapping_sub(share);
    u32::from_le_bytes([component(0, blue, rest), component(0, green, rest), component(0, red, rest), component(0, alpha, rest)])
}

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

/// 絵 `picture` を、描く面 `target` の装置の点 `(left, top)` から重ねる。
///
/// # 契約
/// - 拒む: 32 ビットでない面、幅の無い絵、画素を読み書きできなければ `End`
/// - 後: 切り抜きの中の、絵の下の画素が [`over`] の値 @test(sake::wizard themebtn_matches_japanese_windows) @test(sake::wizard themebar_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の部分を書いた後で止まる
///
/// 篩型で絞らない: 座標はどの値でも (切り抜く)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, (i64, i64), Picture) -> Result<(), End>)]
pub(super) fn lay(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, (left, top): (i64, i64), picture: Picture) -> Result<(), End> {
    let (width, height) = picture.size().ok_or_else(|| sake::win::state("幅の無い絵"))?;
    cover(ctx, api, target, Area::at(Point { x: left, y: top }, Size { width, height }), |x, y| picture.at(x, y))
}

/// 絵 `sliced` を、描く面 `target` の装置の矩形 `area` に、縁を残して幅を合わせ、薄めて重ねる。
///
/// # 契約
/// - 拒む: 32 ビットでない面、矩形より低い絵、画素を読み書きできなければ `End`
/// - 後: 切り抜きの中の矩形の画素が、[`column`] の列の画素を [`faded`] で薄めて [`over`] で重ねた値 @test(sake::wizard wizrange_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の部分を書いた後で止まる
pub(super) fn slice(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, sliced: Sliced) -> Result<(), End> {
    let width = area.right.saturating_sub(area.left);
    cover(ctx, api, target, area, |x, y| Some(faded(sliced.picture.at(column(sliced.sides, width, x)?, y)?, sliced.share)))
}

/// 描く面 `target` の装置の矩形 `area` に、左上からの位置の画素を返す `pixel` を重ねる。
///
/// # 契約
/// - 拒む: 32 ビットでない面、`pixel` が矩形の中の画素を返さないか、画素を読み書きできなければ `End`
/// - 後: 切り抜きの中の矩形の画素が [`over`] の値 @test(sake::wizard themebtn_matches_japanese_windows) @test(sake::wizard wizrange_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の部分を書いた後で止まる
///
/// 篩型で絞らない: 位置はどの値でも (絵の外の画素は `pixel` が拒む)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, F) -> Result<(), End>)]
fn cover<F: Fn(i64, i64) -> Option<u32>>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, pixel: F) -> Result<(), End> {
    if target.pixels.layout().depth() != Depth::Rgb32 {
        return Err(unsupported(api, Gdi32Case::SpriteDepth));
    }
    for part in target.clip.intersect(area).areas() {
        paint(ctx, &target.pixels, *part, |x, y, old| {
            let pixel = pixel(i64::from(x).wrapping_sub(area.left), i64::from(y).wrapping_sub(area.top)).ok_or_else(|| sake::win::state("絵の外の画素"))?;
            Ok(over(pixel, old))
        })?;
    }
    Ok(())
}

/// 描く面 `target` の装置の矩形 `area` を、不透明な色 `color` にする。
///
/// # 契約
/// - 拒む: 32 ビットでない面、画素を読み書きできなければ `End`
/// - 後: 切り抜きの中の矩形の画素が、上の 8 ビットが 0xFF の `color` @test(sake::wizard themebar_matches_japanese_windows)
/// - 変える: ctx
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
