//! 指す点とキャレット: 掴んだつまみの位置と、フォーカスを持つ棒の灰色のキャレット。

use sake_geom::{Point, Rect};
use sake_num::{Absent, OrAbsent as _};

use super::{Shape, dragged, thumb};
use crate::scroll::Range;

/// 始めから `grab` の所を掴んだつまみを、点 `pt` まで動かした棒の位置 (nTrackPos)。指す点が棒から遠ければ、つまみは動かす前の
/// 所へ戻る (Windows 実機 guest/scrollmsg.golden の drag)。
#[must_use]
pub fn dragged_to(shape: Shape, range: Range, (pt, grab): (Point<i32>, i32)) -> i32 {
    let from = if near(shape, pt) { shape.along(pt).saturating_sub(grab) } else { thumb(shape, range).map(|span| span.from).absent(Absent::NotFound, 0) };
    dragged(shape, range, from)
}

/// ドラッグで指す点が棒の近くか: 太さの向きに太さの 8 倍、長さの向きに 2 倍まで離れた所。
const fn near(shape: Shape, pt: Point<i32>) -> bool {
    let (across, along) = if shape.vertical { (pt.x, pt.y) } else { (pt.y, pt.x) };
    let thickness = shape.thickness();
    let side = thickness.saturating_mul(8);
    let ends = thickness.saturating_mul(2);
    across >= side.saturating_neg() && across < thickness.saturating_add(side) && along >= ends.saturating_neg() && along < shape.length().saturating_add(ends)
}

/// フォーカスを持つ棒の、つまみの中で点滅するキャレットの矩形。つまみが無ければ `None`。
#[must_use]
pub fn caret(shape: Shape, range: Range) -> Option<Rect<i32>> {
    let Rect { left, top, right, bottom } = shape.band(thumb(shape, range)?);
    Some(Rect { left: left.saturating_add(2), top: top.saturating_add(2), right: right.saturating_sub(2), bottom: bottom.saturating_sub(2) })
}

/// 灰色のキャレットが反転する画素: `area` の中の、座標の和が奇数のもの。
#[must_use]
pub fn gray(area: Rect<i32>) -> Vec<Rect<i32>> {
    let Rect { left, top, right, bottom } = area;
    let mut pixels = Vec::new();
    for y in top..bottom {
        for x in left..right {
            if (x ^ y) & 1 == 1 {
                pixels.push(Rect { left: x, top: y, right: x.saturating_add(1), bottom: y.saturating_add(1) });
            }
        }
    }
    pixels
}
