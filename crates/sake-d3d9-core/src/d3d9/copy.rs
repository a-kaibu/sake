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
