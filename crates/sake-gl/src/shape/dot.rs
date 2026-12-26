//! 点の画素 (kikizake の opengl の points-*・point-*・smooth-points-*、Windows 実機)。

use sake_geom::Point;
use crate::number::whole;
use crate::shape::grid::{Spot, Sub};

/// 点の画素の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Square {
    /// 左の列と下の行。
    pub corner: [i64; 2],
    /// 一辺の画素の数。
    pub side: i64,
}

impl Square {
    /// 格子の点 `at` の、大きさ `size` の点。
    ///
    /// # 契約
    /// - 後: 一辺は 1 から 10 に止めて丸めた数。奇数なら点のある画素が中央、偶数なら最も近い画素の角が中央。画素は上から数えるので、
    ///   境目のちょうど上の点は右と下の画素に入る @test(points_count_from_the_top)
    #[must_use]
    pub fn new(at: Spot, size: f32) -> Square {
        let side = whole(f64::from(size.clamp(1.0, 10.0)).round());
        let half = side >> 1;
        // 奇数の点は点のある画素、偶数の点は半画素ずらした先の画素の角が中央。縦は下から数えるので、境目を一つ下へ寄せる。
        let shift = if side & 1 == 1 { 0 } else { 128 };
        let (Sub(x), Sub(y)) = (at.x, at.y);
        let center = [Sub(x.saturating_add(shift)), Sub(y.saturating_add(shift).saturating_sub(1))];
        Square { corner: center.map(|at| at.pixel().saturating_sub(half)), side }
    }
}

/// 滑らかな点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disc {
    /// 中央。
    center: Spot,
    /// 半径 (1/256 画素)。
    radius: i64,
}

impl Disc {
    /// 格子の点 `center` の、大きさ `size` の滑らかな点。
    ///
    /// # 契約
    /// - 後: 直径は 0.5 から 10 に止めて 1/8 に丸めた数 @test(discs_count_their_samples)
    #[must_use]
    pub fn new(center: Spot, size: f32) -> Disc {
        Disc { center, radius: whole((f64::from(size.clamp(0.5, 10.0)) * 8.0 + 0.5).floor() * 16.0) }
    }

    /// 掛かりうる画素の、列の範囲と行の範囲。
    ///
    /// # 契約
    /// - 後: 範囲の外の画素の [`Disc::covered`] は 0 @test(discs_count_their_samples)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub fn reach(&self) -> [core::ops::Range<i64>; 2] {
        [self.center.x, self.center.y].map(|Sub(at)| Sub(at.saturating_sub(self.radius)).pixel()..Sub(at.saturating_add(self.radius)).pixel().saturating_add(1))
    }

    /// 画素 (x, y) の 16 の標本のうち、円の内側のものの数。
    ///
    /// # 契約
    /// - 後: 0 から 16。円の上の標本は外 @test(discs_count_their_samples)
    ///
    /// 篩型で絞らない: どの画素でも
    #[must_use]
    pub fn covered(&self, Point { x, y }: Point<i64>) -> f32 {
        let square = |at: Sub, pixel: i64, sample: i64| {
            let far = Sub(pixel.saturating_mul(256).saturating_add(sample)).past(at);
            far.saturating_mul(far)
        };
        let samples = [32, 96, 160, 224];
        let mut count = 0.0;
        for across in samples {
            for up in samples {
                if square(self.center.x, x, across).saturating_add(square(self.center.y, y, up)) < self.radius.saturating_mul(self.radius) {
                    count += 1.0;
                }
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use sake_geom::Point;
    use super::{Disc, Square};
    use crate::shape::grid::{Spot, Sub};

    #[test]
    fn points_count_from_the_top() {
        let square = |x: i64, y: i64, size: f32| Square::new(Spot { x: Sub(x), y: Sub(y) }, size);
        assert_eq!(square(576, 576, 1.0), Square { corner: [2, 2], side: 1 });
        // 境目の上の点は、右と下の画素に入る。
        assert_eq!((square(512, 512, 1.0).corner, square(511, 513, 1.0).corner), ([2, 1], [1, 2]));
        assert_eq!((square(576, 576, 3.4), square(576, 704, 2.0)), (Square { corner: [1, 1], side: 3 }, Square { corner: [1, 2], side: 2 }));
        assert_eq!(square(640, 640, 2.0).corner, [2, 1]);
        assert_eq!((square(1408, 1408, 99.0).side, square(1408, 1408, 0.1).side), (10, 1));
    }

    #[test]
    fn discs_count_their_samples() {
        let disc = Disc::new(Spot { x: Sub::center(2), y: Sub::center(2) }, 1.0);
        assert_eq!((disc.covered(Point { x: 2, y: 2 }), disc.covered(Point { x: 1, y: 2 })), (12.0, 0.0));
        assert_eq!(disc.reach(), [2..4, 2..4]);
        assert_eq!(Disc::new(Spot { x: Sub::center(2), y: Sub::center(2) }, 9.0).covered(Point { x: 4, y: 2 }), 16.0);
    }
}

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random {
    use sake_geom::Point;
    use proptest::prelude::*;

    use super::Disc;
    use crate::shape::grid::{Spot, Sub};

    proptest! {
        #[test]
        fn pixels_out_of_reach_are_not_covered(x in -2000i64..2000, y in -2000i64..2000, size in 0.0f32..12.0, column in -16i64..16, row in -16i64..16) {
            let disc = Disc::new(Spot { x: Sub(x), y: Sub(y) }, size);
            let [columns, rows] = disc.reach();
            let bare = disc.covered(Point { x: column, y: row }).to_bits() == 0;
            prop_assert!((columns.contains(&column) && rows.contains(&row)) || bare);
        }
    }
}
