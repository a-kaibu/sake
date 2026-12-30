//! 視覚スタイルの小さい絵を地に重ねる計算。
//!
//! 日本語版 Windows 実機 (808、guest/themebtn.ja-golden) の白・黒・灰の地の全ての画素が、先に不透明度を掛けた絵の画素に、地の画素の
//! (255 - 不透明度) / 255 倍を最も近い数に丸めて足したもの。上の 8 ビットも同じに混ぜる。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};
use sake_raster::gdi::region::Area;
use sake_raster::geom::Point;

/// 絵の一辺。
pub const SIDE: usize = 13;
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
    /// - 後: `sprite` の行を上から並べた絵 @test(sake::guests japan::themebtn::the_japanese_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(&Sprite) -> Self)]
    pub const fn square(sprite: &'static Sprite) -> Picture {
        Picture { pixels: sprite.as_flattened(), width: SIDE }
    }

    /// 絵の左上から `x` 列・`y` 行の画素。
    ///
    /// # 契約
    /// - 拒む: 絵の外は `None`
    /// - 後: その画素 @test(sake::guests japan::themebtn::the_japanese_host_matches_windows) @test(sake::guests japan::themebar::the_japanese_host_matches_windows)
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
    /// - 後: 幅と、画素の数を幅で割った高さ @test(sake::guests japan::themebar::the_japanese_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<(i64, i64)>)]
    pub fn size(self) -> Option<(i64, i64)> {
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
/// - 後: 幅が縁の和より広ければ、縁は絵のまま、間は絵の `left` 列目。狭ければ幅を縁の和で分けた (左は切り捨て) それぞれの中の、列の真ん中に当たる縁の列 @kani(gdi_sliced_columns) @test(sake::guests japan::wizrange::the_japanese_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn((i64, i64), i64, i64) -> Option<i64>)]
fn column((left, right): (i64, i64), width: i64, x: i64) -> Option<i64> {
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
#[must_use]
#[flux_rs::spec(fn(i64, i64, i64) -> i64)]
fn middle(x: i64, size: i64, drawn: i64) -> i64 {
    quotient(x.saturating_mul(2).saturating_add(1).saturating_mul(size), drawn.saturating_mul(2))
}

/// `value` を `by` で割った数。
///
/// # 契約
/// - 後: 0 へ丸めた商。`by` が 0 なら 0 @kani(gdi_sliced_columns)
#[must_use]
#[flux_rs::spec(fn(i64, i64) -> i64)]
fn quotient(value: i64, by: i64) -> i64 {
    value.checked_div(by).absent(Absent::DividedByZero, 0)
}

/// 先に不透明度を掛けた画素 `source` を、さらに `share` / 255 倍に薄めた画素。
///
/// # 契約
/// - 後: 四つの成分のそれぞれの、`share` / 255 倍の最も近い数 @kani(gdi_faded_pixels) @test(sake::guests japan::wizrange::the_japanese_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(u32, u8) -> u32)]
const fn faded(source: u32, share: u8) -> u32 {
    let [blue, green, red, alpha] = source.to_le_bytes();
    let rest = u8::MAX.wrapping_sub(share);
    u32::from_le_bytes([component(0, blue, rest), component(0, green, rest), component(0, red, rest), component(0, alpha, rest)])
}

/// 重ねる二つの画素 (どちらも 8 ビットの四つの成分)。
#[derive(Clone, Copy, Debug)]
pub struct Layers {
    /// 上に重ねる、先に不透明度を掛けた画素。
    pub source: u32,
    /// 地の画素。
    pub ground: u32,
}

/// 先に不透明度を掛けた画素 `source` を、地の画素 `ground` に重ねた画素 。
///
/// # 契約
/// - 後: 成分ごとの [`component`] @kani(gdi_sprite_over) @test(sake::guests japan::themebtn::the_japanese_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Layers) -> u32)]
pub const fn over(Layers { source, ground }: Layers) -> u32 {
    let [blue, green, red, alpha] = source.to_le_bytes();
    let [under_blue, under_green, under_red, under_alpha] = ground.to_le_bytes();
    u32::from_le_bytes([component(blue, under_blue, alpha), component(green, under_green, alpha), component(red, under_red, alpha), component(alpha, under_alpha, alpha)])
}

/// [`over`] の成分一つ (`alpha` は重ねる画素の不透明度)。
///
/// # 契約
/// - 後: `source` に、`ground` × (255 - `alpha`) を 255 で割った最も近い数を足した値。255 で止まる @kani(gdi_sprite_over)
#[must_use]
#[flux_rs::spec(fn(u8, u8, u8) -> u8)]
const fn component(source: u8, ground: u8, alpha: u8) -> u8 {
    // 255 で割った最も近い数は、x = 積 + 128 の (x + x / 256) / 256。
    let [low, high] = u16::from_le_bytes([ground, 0]).wrapping_mul(u16::from_le_bytes([u8::MAX.wrapping_sub(alpha), 0])).wrapping_add(128).to_le_bytes();
    let (_, carried) = low.overflowing_add(high);
    source.saturating_add(if carried { high.saturating_add(1) } else { high })
}

/// 高さ `from` の絵を高さ `to` に伸び縮みさせて描くときの、上から `y` 行目に来る絵の行 (Windows 実機 guest/progcc6.golden の、高さ 10 から
/// 48 の棒の光と明るくする絵)。
///
/// # 契約
/// - 拒む: 描く高さの外の行は `None`
/// - 後: 描く行の真ん中に当たる絵の行で、ちょうど二つの行の境なら上の行。`to` が `from` なら `y` @kani(gdi_stretched_rows)
#[must_use]
#[flux_rs::spec(fn(i64, Heights) -> Option<i64>)]
fn stretched(y: i64, Heights { from, to }: Heights) -> Option<i64> {
    (0..to).contains(&y).then(|| quotient(y.saturating_mul(2).saturating_add(1).saturating_mul(from).saturating_sub(1), to.saturating_mul(2)))
}

/// 絵の高さと、描く高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Heights {
    /// 絵の高さ。
    from: i64,
    /// 描く高さ。
    to: i64,
}

impl Picture {
    /// 装置の矩形 `area` の左上に絵の左上を置き、高さを矩形に合わせたときの、装置の画素 `on` に来る絵の画素。
    ///
    /// # 契約
    /// - 拒む: 絵の外は `None`
    /// - 後: `on` から `area` の左上を引いた列と、[`stretched`] の行の画素 @test(a_picture_is_read_from_the_corner_of_its_area)
    #[must_use]
    pub fn under(self, area: Area, on: Point<u32>) -> Option<u32> {
        let Point { x, y } = within(area, on);
        let (_, tall) = self.size()?;
        self.at(x, stretched(y, Heights { from: tall, to: area.bottom.saturating_sub(area.top) })?)
    }
}

impl Sliced {
    /// 装置の矩形 `area` に幅を合わせて描くときの、装置の画素 `on` に来る、薄めた絵の画素。
    ///
    /// # 契約
    /// - 拒む: 矩形の外の列と行は `None`
    /// - 後: [`column`] の列と [`stretched`] の行の画素を [`faded`] で薄めた値 @test(a_sliced_picture_keeps_its_sides) @test(sake::guests japan::wizrange::the_japanese_host_matches_windows)
    #[must_use]
    pub fn under(self, area: Area, on: Point<u32>) -> Option<u32> {
        let Point { x, y } = within(area, on);
        let width = area.right.saturating_sub(area.left);
        let (_, tall) = self.picture.size()?;
        let row = stretched(y, Heights { from: tall, to: area.bottom.saturating_sub(area.top) })?;
        Some(faded(self.picture.at(column(self.sides, width, x)?, row)?, self.share))
    }
}

/// 装置の画素 `on` の、矩形 `area` の左上からの位置。
fn within(area: Area, on: Point<u32>) -> Point<i64> {
    Point { x: i64::from(on.x).wrapping_sub(area.left), y: i64::from(on.y).wrapping_sub(area.top) }
}
