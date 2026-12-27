//! 伸縮する転送 (StretchBlt・StretchDIBits) の、転送先の画素と転送元の画素の対応。

use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use std::ops::Range;

/// BLACKONWHITE: 縮む方向の画素を積 (AND) で畳む。
const BLACK_ON_WHITE: u32 = 1;
/// WHITEONBLACK: 縮む方向の画素を和 (OR) で畳む。
const WHITE_ON_BLACK: u32 = 2;
/// COLORONCOLOR: 画素を一つ選ぶ。
const COLOR_ON_COLOR: u32 = 3;

/// 一つの伸縮: 転送元の大きさ、転送先の大きさと左上、伸縮のモード。
///
/// 実機で測った規則 (guest/gdistr.golden):
/// - 拡大は転送先の画素の真ん中にいちばん近い転送元の画素 ((2×先+1)×元÷(2×先の数) の切り捨て — 3→5 は 0,0,1,2,2)。
/// - 縮小はモードで変わる: BLACKONWHITE (作ったとき) は画素の積 (AND)、WHITEONBLACK は和 (OR)、COLORONCOLOR は真ん中にいちばん近い画素を選ぶ。
/// - COLORONCOLOR で一軸だけ 1 画素伸縮するときは末尾の画素を繰り返すか落とす (kikizake scale-x・scale-y)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    /// 転送元の大きさ。
    pub source: Size<i64>,
    /// 転送先の大きさ。
    pub target: Size<i64>,
    /// 転送先の矩形の左上 (装置の座標)。
    pub origin: Point<i64>,
    /// 伸縮のモード。
    pub mode: u32,
}

/// 一つの軸の伸縮。
#[derive(Clone, Copy)]
struct Axis {
    source: i64,
    target: i64,
    /// もう一つの軸が伸縮しないか。
    other_unscaled: bool,
}

impl Axis {
    /// 転送先の位置 `at` に対応する転送元の区間。
    fn span(self, at: i64, mode: u32) -> Option<Range<i64>> {
        let Axis { source, target, other_unscaled } = self;
        if matches!(mode, BLACK_ON_WHITE | WHITE_ON_BLACK) && source > target {
            let edge = |i: i64| i.checked_mul(source)?.checked_div(target);
            return Some(edge(at)?..edge(at.checked_add(1)?)?);
        }
        let index = match mode {
            // GDI.STRETCH.DDA: 一軸だけ 1 画素伸縮するときは末尾の画素を繰り返すか落とす。
            COLOR_ON_COLOR if source > 0 && other_unscaled && source.abs_diff(target) == 1 => at.min(source.saturating_sub(1)),
            // (2i + 1) × 元 ÷ (2 × 先) で画素の中央を選ぶ。
            _ => at.checked_mul(2)?.checked_add(1)?.checked_mul(source)?.checked_div(target.checked_mul(2)?)?,
        };
        Some(index..index.checked_add(1)?)
    }

    /// 転送先の位置 `at` に写る、転送元のただ一つの位置。どちらかが範囲の外か、一画素に決まらなければ `None`。
    fn single(self, at: i64, mode: u32) -> Option<usize> {
        if !(0..self.target).contains(&at) {
            return None;
        }
        let span = self.span(at, mode)?;
        if !(0..self.source).contains(&span.start) || span.end.checked_sub(span.start)? != 1 {
            return None;
        }
        usize::try_from(span.start).ok()
    }
}

impl Stretch {
    const fn across(&self) -> Axis {
        Axis { source: self.source.width, target: self.target.width, other_unscaled: self.source.height == self.target.height }
    }

    const fn down(&self) -> Axis {
        Axis { source: self.source.height, target: self.target.height, other_unscaled: self.source.width == self.target.width }
    }

    /// 転送先の左から `at` 番目の列に対応する、転送元の列の区間。あふれるか転送先の幅が 0 なら `None`。
    #[must_use]
    pub fn columns(&self, at: i64) -> Option<Range<i64>> {
        self.across().span(at, self.mode)
    }

    /// 転送先の上から `at` 番目の行に対応する、転送元の行の区間。あふれるか転送先の高さが 0 なら `None`。
    #[must_use]
    pub fn lines(&self, at: i64) -> Option<Range<i64>> {
        self.down().span(at, self.mode)
    }

    /// 装置の座標 `at` の列に写る、転送元のただ一つの列。転送先の外か、一画素に決まらなければ `None`。
    #[must_use]
    pub fn column(&self, at: i64) -> Option<usize> {
        self.across().single(at.checked_sub(self.origin.x)?, self.mode)
    }

    /// 装置の座標 `at` の行に写る、転送元のただ一つの行。転送先の外か、一画素に決まらなければ `None`。
    #[must_use]
    pub fn line(&self, at: i64) -> Option<usize> {
        self.down().single(at.checked_sub(self.origin.y)?, self.mode)
    }

    /// 転送先の装置の座標 `at` の色。`pixels` は転送元の矩形を上の行から並べたもの。縮む方向ではモードに従って畳む。
    /// 転送元の画素の番号が作れないか並びの外に当たる区間は `None`。
    #[must_use]
    pub fn pixel(&self, pixels: &[u32], at: Point<i64>) -> Option<u32> {
        let columns = self.columns(at.x.checked_sub(self.origin.x)?)?;
        let lines = self.lines(at.y.checked_sub(self.origin.y)?)?;
        let coord = |n: i64| usize::try_from(n).ok();
        let width = self.source.width;
        // 単一点は直接読む。幅や高さが 0 のときも、負の添字は拒み、画素が無ければ黒。
        if pixels.is_empty() || (columns.end.abs_diff(columns.start) == 1 && lines.end.abs_diff(lines.start) == 1) {
            let offset = lines.start.checked_mul(width)?.checked_add(columns.start)?;
            return Some(pixels.get(coord(offset)?).copied().absent(Absent::PastEnd, 0));
        }
        // 行の帯を先に確定し、画素ごとの乗算と添字検査を省く。
        let stride = coord(width)?;
        let band = pixels.get(coord(lines.start)?.checked_mul(stride)?..coord(lines.end)?.checked_mul(stride)?)?;
        let (left, right) = (coord(columns.start)?, coord(columns.end)?);
        let product = self.mode == BLACK_ON_WHITE;
        let mut color = if product { u32::MAX } else { 0 };
        for line in band.chunks_exact(stride.max(1)) {
            let span = line.get(left..right)?;
            color = if product { span.iter().fold(color, |acc, pixel| acc & pixel) } else { span.iter().fold(color, |acc, pixel| acc | pixel) };
        }
        Some(color)
    }
}

#[cfg(test)]
mod tests;
