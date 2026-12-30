//! 64 ビットの座標の四角。

use super::*;

impl Rect<i64> {
    /// 左上と大きさから。
    ///
    /// # 契約
    /// - 後: 左上が `corner`、右下が大きさを (上限で止めて) 足した点の矩形 @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    pub const fn at(corner: Point<i64>, size: Size<i64>) -> Rect<i64> {
        Rect { left: corner.x, top: corner.y, right: corner.x.saturating_add(size.width), bottom: corner.y.saturating_add(size.height) }
    }

    /// 平行に動かす。
    ///
    /// # 契約
    /// - 後: 各点を `by` だけ動かした矩形 (上限で止める) @test(regions_hold_exactly_their_points)
    #[must_use]
    pub const fn shift(self, by: Point<i64>) -> Rect<i64> {
        Rect {
            left: self.left.saturating_add(by.x),
            top: self.top.saturating_add(by.y),
            right: self.right.saturating_add(by.x),
            bottom: self.bottom.saturating_add(by.y),
        }
    }

    /// `cut` に重ならない部分 (互いに重ならない 4 つまでの矩形。上・下の帯と、その間の左・右)。
    ///
    /// # 契約
    /// - 後: `cut` に含まれない点をちょうど一度ずつ含む、空でない 4 つまでの矩形 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn subtract(self, cut: Rect<i64>) -> Vec<Rect<i64>> {
        self.pieces(cut).into_iter().filter(|piece| !piece.is_empty()).collect()
    }

    /// `cut` を除いた残りの、上・下・左・右の矩形 (重ならなければ一つ目が `self` そのもの)。空の矩形も入る。
    ///
    /// # 契約
    /// - 後: `self` にあって `cut` に無い点はちょうど一つの矩形に、他の点はどの矩形にも入らない @kani(gdi_region_remove) @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn pieces(self, cut: Rect<i64>) -> [Rect<i64>; 4] {
        let overlap = self.intersect(cut);
        if overlap.is_empty() {
            let none = Rect { left: 0, top: 0, right: 0, bottom: 0 };
            return [self, none, none, none];
        }
        [
            Rect { left: self.left, top: self.top, right: self.right, bottom: overlap.top },
            Rect { left: self.left, top: overlap.bottom, right: self.right, bottom: self.bottom },
            Rect { left: self.left, top: overlap.top, right: overlap.left, bottom: overlap.bottom },
            Rect { left: overlap.right, top: overlap.top, right: self.right, bottom: overlap.bottom },
        ]
    }
}

/// `a` から `b` への辺の、点 `at` での値 (右側が正)。面の上で時計回りの三角形なら、三つ目の頂点で正。
///
/// # 契約
/// - 後: 辺と点の外積 (上限で止める) @test(sake::guests d3d9draw::the_default_host_matches_windows)
#[must_use]
pub const fn edge(a: Point<i64>, b: Point<i64>, at: Point<i64>) -> i64 {
    let across = b.x.saturating_sub(a.x).saturating_mul(at.y.saturating_sub(a.y));
    across.saturating_sub(b.y.saturating_sub(a.y).saturating_mul(at.x.saturating_sub(a.x)))
}
