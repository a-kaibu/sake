//! 点の画素 (kikizake の opengl の points-*・point-*・smooth-points-*、Windows 実機)。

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
    /// 窓の座標 `place` の、大きさ `size` の点。`pivot` は、画素の境目のちょうど上の点が寄る所。
    ///
    /// # 契約
    /// - 後: 一辺は 1 から 10 に止めて丸めた数。奇数なら点のある画素が中央、偶数なら最も近い画素の角が中央。境目のちょうど上は `pivot` の側 @test(points_lean_toward_the_pivot)
    ///
    /// 篩型で絞らない: どの座標でも
    #[must_use]
    #[flux_rs::spec(fn([f64; 2], f32, [f64; 2]) -> Square)]
    pub fn new([x, y]: [f64; 2], size: f32, [right, up]: [f64; 2]) -> Square {
        let side = whole(f64::from(size.clamp(1.0, 10.0)).round());
        let half = side >> 1;
        let within = |at: f64, toward: bool| if at.floor() == at && !toward { whole(at.floor()).saturating_sub(1) } else { whole(at.floor()) };
        let near = |at: f64, toward: bool| if (at + 0.5).floor() == at + 0.5 && !toward { whole(at.floor()) } else { whole((at + 0.5).floor()) };
        let center = if side & 1 == 1 { [within(x, x <= right), within(y, y < up)] } else { [near(x, x < right), near(y, y < up)] };
        Square { corner: center.map(|at| at.saturating_sub(half)), side }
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
    #[flux_rs::spec(fn(&Self) -> [core::ops::Range<i64>; 2])]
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
    #[flux_rs::spec(fn(&Self, i64, i64) -> f32)]
    pub fn covered(&self, x: i64, y: i64) -> f32 {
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

/// 窓の座標 `place` が、左下 `origin` で大きさ `size` の窓の中か。
///
/// # 契約
/// - 後: 辺の上は中 @test(points_lean_toward_the_pivot)
///
/// 篩型で絞らない: どの座標でも
#[must_use]
#[flux_rs::spec(fn([f64; 2], [f64; 2], [f64; 2]) -> bool)]
pub fn inside([x, y]: [f64; 2], [left, bottom]: [f64; 2], [width, height]: [f64; 2]) -> bool {
    (left..=left + width).contains(&x) && (bottom..=bottom + height).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::{Disc, Square, inside};
    use crate::shape::grid::{Spot, Sub};

    #[test]
    fn points_lean_toward_the_pivot() {
        let square = |x: f64, y: f64, size: f32| Square::new([x, y], size, [3.0, 1.0]);
        assert_eq!(square(2.25, 2.25, 1.0), Square { corner: [2, 2], side: 1 });
        // 境目の上の点は、(3, 1) の側の画素に入る。
        assert_eq!([(2.0, 0.0), (3.0, 1.0), (4.0, 2.0)].map(|(x, y)| square(x, y, 1.0).corner), [[2, 0], [3, 0], [3, 1]]);
        assert_eq!((square(2.25, 2.25, 3.4), square(2.25, 2.75, 2.0)), (Square { corner: [1, 1], side: 3 }, Square { corner: [1, 2], side: 2 }));
        assert_eq!([(2.5, 0.5), (3.5, 1.5)].map(|(x, y)| square(x, y, 2.0).corner), [[2, 0], [2, 0]]);
        assert_eq!((square(5.5, 5.5, 99.0).side, square(5.5, 5.5, 0.1).side), (10, 1));
        assert_eq!([[0.0, 4.0], [4.1, 0.0]].map(|at| inside(at, [0.0; 2], [4.0; 2])), [true, false]);
    }

    #[test]
    fn discs_count_their_samples() {
        let disc = Disc::new(Spot { x: Sub::center(2), y: Sub::center(2) }, 1.0);
        assert_eq!((disc.covered(2, 2), disc.covered(1, 2)), (12.0, 0.0));
        assert_eq!(disc.reach(), [2..4, 2..4]);
        assert_eq!(Disc::new(Spot { x: Sub::center(2), y: Sub::center(2) }, 9.0).covered(4, 2), 16.0);
    }
}
