//! 面の矩形の写しの、位置とバイトの並び。
//!
//! 実機 (guest/d3d9copy.golden): 写した先の矩形は、左上が負でなく面の中に収まるときだけ受ける。

use sake_num::host_len;
use sake_raster::geom::Rect;

use super::surface::Shape;

/// 写した先の左上。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    /// 左。
    pub left: i32,
    /// 上。
    pub top: i32,
}

/// 矩形 `part` の幅と高さ。
///
/// # 契約
/// - 後: 右と左、下と上の差 (裏返しなら 0) @kani(d3d9_copies_stay_inside)
///
/// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
#[must_use]
pub const fn extent(part: Rect<u32>) -> [u32; 2] {
    [part.right.saturating_sub(part.left), part.bottom.saturating_sub(part.top)]
}

/// 矩形 `part` と同じ大きさの矩形を `corner` に置いた、形 `shape` の面の矩形。
///
/// # 契約
/// - 拒む: 左上が負か、右か下が面の外なら `None` @test(a_rectangle_is_placed_only_inside_the_surface) @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 後: 左上が `corner` で大きさが `part` の矩形 @kani(d3d9_copies_stay_inside)
///
/// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
#[must_use]
pub fn placed(corner: Corner, part: Rect<u32>, shape: Shape) -> Option<Rect<u32>> {
    let [width, height] = extent(part);
    let (left, top) = (u32::try_from(corner.left).ok()?, u32::try_from(corner.top).ok()?);
    let (right, bottom) = (left.checked_add(width)?, top.checked_add(height)?);
    (right <= shape.width && bottom <= shape.height).then_some(Rect { left, top, right, bottom })
}

/// 画素の行の在りか: `base` の `start` バイト先から `pitch` バイトごと。
#[derive(Clone, Copy, Debug)]
pub struct Lines {
    /// 面の始まりの番地。
    pub base: u32,
    /// 初めの行の、面の先頭からのバイト数。
    pub start: u32,
    /// 行の間隔。
    pub pitch: u32,
}

impl Lines {
    /// `index` 番の行の番地。
    ///
    /// # 契約
    /// - 拒む: 番地が 32 ビットに収まらなければ `None`
    /// - 後: `base + start + index * pitch` @test(lines_are_a_pitch_apart)
    ///
    /// 篩型で絞らない: 番地はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn at(self, index: usize) -> Option<u32> {
        let skip = u32::try_from(index).ok()?.checked_mul(self.pitch)?;
        self.base.checked_add(self.start)?.checked_add(skip)
    }
}

/// 写しの指定。
#[derive(Clone, Copy, Debug)]
pub struct Copying {
    /// 写す元の形。
    pub from: Shape,
    /// 写す矩形。
    pub part: Rect<u32>,
    /// 写した先の形。
    pub to: Shape,
    /// 写した先の左上。
    pub corner: [u32; 2],
}

impl Copying {
    /// 写した先の矩形。
    ///
    /// # 契約
    /// - 後: 左上が `corner` で大きさが `part` (32 ビットの端で止まる) @test(a_strip_has_the_addresses_and_bytes_of_its_bands)
    ///
    /// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
    #[must_use]
    pub const fn destination(self) -> Rect<u32> {
        let [left, top] = self.corner;
        let [width, height] = extent(self.part);
        Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) }
    }
}

/// 帯一つの、元と先の面の先頭からのバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    /// 写す元。
    pub from: u32,
    /// 写した先。
    pub into: u32,
}

/// 矩形の写しを続きの帯に分けたもの。帯は同じ長さで、上から順に並ぶ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strip {
    /// 帯。
    pub bands: Vec<Band>,
    /// 帯一つのバイト数。
    pub line: u32,
}

impl Strip {
    /// `copying` の帯。
    ///
    /// # 契約
    /// - 拒む: 位置が 32 ビットに収まらなければ `None`
    /// - 後: どちらの面でも幅いっぱいの矩形なら一つの帯、他は塊の行ごと @test(a_strip_covers_the_rows_of_the_rectangle) @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9copy::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 矩形はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn of(copying: Copying) -> Option<Strip> {
        let Copying { from, part, to, corner: [left, top] } = copying;
        let [width, height] = extent(part);
        let (pitch, into_pitch, line) = (from.row_bytes()?, to.row_bytes()?, from.line_bytes(width)?);
        let (side, _) = from.cell();
        let lines = height.div_ceil(side);
        let (rows, line) = if line == pitch && line == into_pitch { (1, line.checked_mul(lines)?) } else { (lines, line) };
        let mut bands = Vec::new();
        for row in 0..rows {
            let spot = |left: u32, top: u32, pitch: u32| {
                let top = top.checked_add(row.checked_mul(side)?)?;
                from.offset(Rect { left, top, right: left, bottom: top }, pitch)
            };
            bands.push(Band { from: spot(part.left, part.top, pitch)?, into: spot(left, top, into_pitch)? });
        }
        Some(Strip { bands, line })
    }

    /// 元の面が `from` に、先の面が `into` に在るときの、帯ごとの元と先の番地。
    ///
    /// # 契約
    /// - 拒む: 番地が 32 ビットに収まらなければ `None`
    /// - 後: 帯の順の、番地に位置を足した組 @test(a_strip_covers_the_rows_of_the_rectangle)
    ///
    /// 篩型で絞らない: 番地はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn addresses(&self, surfaces: Surfaces) -> Option<Vec<(u32, u32)>> {
        let Surfaces { from, into } = surfaces;
        self.bands.iter().map(|band| Some((from.checked_add(band.from)?, into.checked_add(band.into)?))).collect()
    }

    /// 面の画素 `pixels` の中の、位置 `into` から始まる帯一つ。
    ///
    /// # 契約
    /// - 拒む: 帯が `pixels` の外なら `None`
    /// - 後: `into` からの `line` バイト @test(a_strip_covers_the_rows_of_the_rectangle)
    /// - 変える: 返した帯を通して pixels
    ///
    /// 篩型で絞らない: 位置はどの値でも (外なら拒む)
    #[must_use]
    pub fn band<'a>(&self, pixels: &'a mut [u8], into: u32) -> Option<&'a mut [u8]> {
        let start = host_len(into);
        pixels.get_mut(start..start.checked_add(host_len(self.line))?)
    }
}

/// 写しの元と先の面の始まりの番地。
#[derive(Clone, Copy, Debug)]
pub struct Surfaces {
    /// 元の面。
    pub from: u32,
    /// 先の面。
    pub into: u32,
}

/// `rows` の各行の始めの `line` バイトを、`pitch` バイトごとに行の始まる `into` の行に上から書く。
///
/// # 契約
/// - 後: 両方の在る行だけ書く @test(rows_are_laid_at_the_pitch) @test(sake::guests d3d9format::the_default_host_matches_windows)
/// - 変える: into
///
/// 篩型で絞らない: バイトはどの値でも (そのまま書くだけ)
pub fn lay_rows<'a>(into: &mut [u8], pitch: u32, rows: impl Iterator<Item = &'a [u8]>, line: usize) {
    for (into, row) in into.chunks_mut(host_len(pitch).max(1)).zip(rows) {
        if let (Some(into), Some(row)) = (into.get_mut(..line), row.get(..line)) {
            into.copy_from_slice(row);
        }
    }
}

#[cfg(test)]
mod tests;
