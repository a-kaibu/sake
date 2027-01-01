//! IDirect3DDevice7::Load の、段ごとに写す矩形 (guest/ddloadxt.golden)。

use sake_raster::geom::Point;
use sake_raster::surface::plane::{Plane, Rect, Unit};

use crate::quads::placed_at;

/// 一つの段で写す、源の矩形と行き先の左上。指定のままの画素で持ち、写すときに塊へ広げる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    /// 源の矩形。
    pub from: Rect,
    /// 行き先の左上。
    pub at: Point<i32>,
}

impl Region {
    /// 一つ下の段の矩形: 左上は半分に切り捨て、右下は半分に切り上げる。
    #[must_use]
    pub fn below(self) -> Self {
        let Self { from: Rect { left, top, right, bottom }, at: Point { x, y } } = self;
        let up = |edge: i32| edge.saturating_add(1) >> 1;
        Self { from: Rect { left: left >> 1, top: top >> 1, right: up(right), bottom: up(bottom) }, at: Point { x: x >> 1, y: y >> 1 } }
    }

    /// 面 `source` から面 `target` へ写す矩形の組。画素のまとまりに揃うように、源は外へ広げて面に収め、行き先の左上は切り下げる。
    /// どちらかの面に収まらなければ `None`。
    #[must_use]
    pub fn rects(self, source: Plane, target: Plane) -> Option<(Rect, Rect)> {
        let Unit { width, height, bytes: _ } = source.format().unit();
        let [wide, high] = [width, height].map(|side| side.cast_signed().max(1));
        let down = |edge: i32, side: i32| edge.saturating_sub(edge.rem_euclid(side));
        let up = |edge: i32, side: i32| down(edge.saturating_add(side.saturating_sub(1)), side);
        let bounds = source.bounds();
        let from = Rect { left: down(self.from.left, wide), top: down(self.from.top, high), right: up(self.from.right, wide).min(bounds.right), bottom: up(self.from.bottom, high).min(bounds.bottom) };
        let to = placed_at(Point { x: down(self.at.x, wide), y: down(self.at.y, high) }, &from)?;
        (source.contains(from) && target.contains(to)).then_some((from, to))
    }
}
