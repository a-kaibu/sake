//! 描く範囲の切り抜き。

use sake_geom::Point;
use sake_save::Save;
use crate::blend::restored;
use crate::cover::{Edges, bounds, raised};
use crate::image::{Area, Image};
use crate::Refusal;
use crate::real::Real;
use super::{Canvas, FAR};

/// 積んだ切り抜き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Clip {
    /// 画素の座標の長方形。
    #[save(1)]
    edges: Edges,
    /// 外側の切り抜きとも重なる、描ける範囲。
    #[save(2)]
    area: Area,
    /// 縁が滑らかか。
    #[save(3)]
    smooth: bool,
}

impl Clip {
    /// 長方形 `rect` の切り抜きを、決まり `canvas` で積むときの値。
    ///
    /// # 契約
    /// - 拒む: 有限でない縁は `WideDrawing`
    /// - 後: 変換した角を囲む長方形。滑らかでなければ真ん中が中にある画素、滑らかなら少しでも掛かる画素 (幅か高さが無ければ左上の角の掛かる一つ) に描ける @test(sake::guests d2dpaint::the_default_host_matches_windows)
    pub fn new(canvas: &Canvas, rect: Edges) -> Result<Clip, Refusal> {
        let edges = bounds(canvas.matrix, rect);
        if !edges.iter().all(|edge| edge.is_finite()) {
            return Err(Refusal::WideDrawing);
        }
        let [left, top, right, bottom] = edges.map(|edge| edge.larger(-FAR).smaller(FAR));
        let [left, top, right, bottom] = if !canvas.smooth {
            [left, top, right, bottom].map(|edge| raised(edge - Real::HALF))
        } else if left.below(right) && top.below(bottom) {
            [left.floored(), top.floored(), raised(right), raised(bottom)]
        } else {
            [left.floored(), top.floored(), raised(left), raised(top)]
        };
        let [left, top, right, bottom] = [left, top, right, bottom].map(|edge| edge.max(0).cast_unsigned());
        let area = Area { left, top, right, bottom }.intersect(canvas.area);
        Ok(Clip { edges, area, smooth: canvas.smooth })
    }

    /// 描ける範囲。
    #[must_use]
    pub const fn area(&self) -> Area {
        self.area
    }

    /// 縁が滑らかか。
    #[must_use]
    pub const fn smooth(&self) -> bool {
        self.smooth
    }

    /// 外したときに、縁の画素へ積む前の画素 `before` ([`Clip::area`] の写し) を混ぜる。`outer` はすぐ外側の切り抜き。
    ///
    /// # 契約
    /// - 後: 滑らかな切り抜きの、縁の掛かる画素だけが、外の割合だけ積む前の画素へ戻る。外側の滑らかな切り抜きと同じ縁は戻さない @test(sake::guests d2dpaint::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Image, &Image, Option<&Clip>))]
    pub fn finish(&self, image: &mut Image, before: &Image, outer: Option<&Clip>) {
        let [left, top, right, bottom] = self.edges;
        if !left.below(right) || !top.below(bottom) {
            return;
        }
        let outer = outer.filter(|outer| outer.smooth).map(|outer| outer.edges);
        let shared = |pick: fn(Edges) -> Real| outer.is_some_and(|outer| pick(outer).equals(pick(self.edges)));
        let [width, height] = image.pixels().map(crate::form::count);
        let across = Side { low: left.larger(Real::ZERO), high: right.smaller(width), low_shared: shared(|[left, _, _, _]| left), high_shared: shared(|[_, _, right, _]| right) };
        let down = Side { low: top.larger(Real::ZERO), high: bottom.smaller(height), low_shared: shared(|[_, top, _, _]| top), high_shared: shared(|[_, _, _, bottom]| bottom) };
        for (x, y) in self.area.places() {
            let Some(below) = before.color(Point { x: x.wrapping_sub(self.area.left), y: y.wrapping_sub(self.area.top) }) else { continue };
            for row in down.outside(y).into_iter().flatten() {
                for column in across.outside(x).into_iter().flatten() {
                    let outside = Real::ONE - (Real::ONE - column) * (Real::ONE - row);
                    if let Some(drawn) = image.color(Point { x, y }) {
                        image.paint(Point { x, y }, restored(drawn, below, outside));
                    }
                }
            }
        }
    }
}

/// 滑らかな切り抜きの、一方の向きの二つの縁。
#[derive(Clone, Copy, Debug)]
struct Side {
    /// 左か上の縁。
    low: Real,
    /// 右か下の縁。
    high: Real,
    /// 左か上の縁が、すぐ外側の切り抜きと同じか。
    low_shared: bool,
    /// 右か下の縁が、すぐ外側の切り抜きと同じか。
    high_shared: bool,
}

impl Side {
    /// 画素 `at` を通る縁ごとの、外の割合。
    ///
    /// # 契約
    /// - 後: 左か上の縁の外の割合と、右か下の縁の外の割合。どちらの縁も掛からない画素は 0 が一つ。外側と同じ縁は 0 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    fn outside(&self, at: u32) -> [Option<Real>; 2] {
        let place = at.cast_signed();
        let (first, last) = (self.low.floored(), raised(self.high));
        let low = if place == first { self.low - Real::from_int(first) } else { Real::ZERO };
        let high = if place == last.wrapping_sub(1) { Real::from_int(last) - self.high } else { Real::ZERO };
        let kept = |share: Real, shared: bool| if shared { Real::ZERO } else { share };
        [
            (Real::ZERO.below(low) || high.is_zero()).then(|| kept(low, self.low_shared)),
            Real::ZERO.below(high).then(|| kept(high, self.high_shared)),
        ]
    }
}
