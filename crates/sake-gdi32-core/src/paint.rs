//! ブラシで塗る画素の位置と模様の計算 (PatBlt と図形の中の塗り)。

use core::iter::StepBy;
use core::ops::Range;

use sake_geom::{Point, Size};
use sake_num::host_len;

use crate::surface::{Area, Depth};
use crate::tile::{Axis, wrap};

#[cfg(test)]
mod tests;

/// 装置の点と大きさの矩形。負の幅・高さは、点の反対の側に同じ大きさの矩形を取る (guest/patworld.golden)。
#[must_use]
pub fn signed_area(at: Point<i64>, size: Size<i32>) -> Area {
    let (width, height) = (i64::from(size.width), i64::from(size.height));
    Area::at(Point { x: at.x.saturating_add(width.min(0)), y: at.y.saturating_add(height.min(0)) }, Size { width: width.saturating_abs(), height: height.saturating_abs() })
}

/// 装置の座標 `at` の画素の、8x8 の網の中の番号。装置の座標に据えつけで、ブラシの原点は効かない。
#[must_use]
pub fn dither_index(at: Point<u32>) -> usize {
    host_len((at.y % 8).wrapping_mul(8).wrapping_add(at.x % 8))
}

/// 網かけのブラシの形 `style` (HS_*) で、装置の座標 `at` の画素が線の上にあるか。
///
/// 実機 (guest/gdihatch.golden): 横は y≡3、縦は x≡4、ななめは x%8=y%8 と x%8+y%8=7。原点の分だけ引く。
#[must_use]
pub const fn hatch_line(style: u32, at: Point<u32>, origin: Point<i32>) -> bool {
    let x = at.x.wrapping_sub(origin.x.cast_unsigned()) % 8;
    let y = at.y.wrapping_sub(origin.y.cast_unsigned()) % 8;
    match style {
        0 => y == 3,
        1 => x == 4,
        2 => x == y,
        3 => x.wrapping_add(y) == 7,
        4 => x == 4 || y == 3,
        _ => x == y || x.wrapping_add(y) == 7,
    }
}

/// 大きさ `tile` の模様を縦の原点 `from` から並べるとき、行 `y` の画素が始まる、模様の並びの中の番号。
#[must_use]
pub fn tile_row(y: u32, from: i32, tile: Size<u32>) -> usize {
    host_len(wrap(y, Axis { origin: from, size: tile.height })).wrapping_mul(host_len(tile.width))
}

/// 模様の一画素のバイト数 (8 ビットより浅い面は、一画素を 1 と数える)。
#[must_use]
pub fn cell_step(depth: Depth) -> u32 {
    u32::from(depth.bits() / 8).max(1)
}

/// 塗る矩形の行の中の、模様の読む位置。
#[derive(Clone, Copy, Debug)]
pub struct Along {
    /// 矩形の左の端の画素の位置。
    pub lead: u32,
    /// 矩形の左の端の列。
    pub left: u32,
    /// 一画素で進む量。
    pub step: u32,
}

impl Along {
    /// 列 `x` の画素の位置。
    #[must_use]
    pub const fn at(self, x: u32) -> u32 {
        self.lead.wrapping_add(x.wrapping_sub(self.left).wrapping_mul(self.step))
    }
}

/// 32 ビットの画素の帯のバイトの範囲を、画素の範囲にする。
#[must_use]
pub const fn words(bytes: Range<usize>) -> Range<usize> {
    bytes.start / 4..bytes.end / 4
}

/// 幅 `width` の 32 ビットの面で、矩形 `area` を含む帯の画素 `cells` の中の、矩形の行ごとの画素の範囲。一行だけの矩形の帯は
/// 既に矩形の列に切ってあるので、帯の全体。矩形が帯に収まらなければ `None`。
#[must_use]
pub fn runs(cells: Range<usize>, width: usize, area: Area) -> Option<Runs> {
    let column = |value: i64| usize::try_from(value).ok();
    let (stride, columns) = if area.top.checked_add(1) == Some(area.bottom) { (cells.len(), 0..cells.len()) } else { (width, column(area.left)?..column(area.right)?) };
    if stride == 0 || columns.start >= columns.end || columns.end > stride || !cells.len().is_multiple_of(stride) {
        return None;
    }
    Some(Runs { rows: cells.step_by(stride), columns })
}

/// [`runs`] の行ごとの画素の範囲。
#[derive(Clone, Debug)]
pub struct Runs {
    rows: StepBy<Range<usize>>,
    columns: Range<usize>,
}

impl Iterator for Runs {
    type Item = Range<usize>;

    fn next(&mut self) -> Option<Range<usize>> {
        let row = self.rows.next()?;
        Some(row.saturating_add(self.columns.start)..row.saturating_add(self.columns.end))
    }
}

/// 幅 `width` の面の、上の行からの画素の番号。
#[must_use]
pub fn pixel_index(at: Point<i64>, width: u32) -> Option<usize> {
    at.y.checked_mul(i64::from(width)).and_then(|row| row.checked_add(at.x)).and_then(|index| usize::try_from(index).ok())
}

/// 下から上でなく上から下へ行の並ぶ DIB の大きさ (高さを負にする)。
#[must_use]
pub const fn top_down(size: Size<u32>) -> Option<Size<i32>> {
    match size.height.cast_signed().checked_neg() {
        Some(height) => Some(Size { width: size.width.cast_signed(), height }),
        None => None,
    }
}

/// ゲストのメモリの点の列 (x と y の 32 ビットの対) の先頭の番地。
#[derive(Clone, Copy, Debug)]
pub struct Points(pub u32);

impl Points {
    /// `index` 番目の点の番地。32 ビットを越えれば `None`。
    #[must_use]
    pub const fn at(self, index: u32) -> Option<u32> {
        match index.checked_mul(8) {
            Some(offset) => self.0.checked_add(offset),
            None => None,
        }
    }
}
