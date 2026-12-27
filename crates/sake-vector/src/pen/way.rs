//! ペンの計算に使う向きと長さ。

use crate::cover::moved;
use crate::figure::Point;
use crate::matrix::Matrix;
use crate::real::Double;

/// 塗る先の画素の座標の、点か向き。
pub type Way = sake_raster::geom::Point<Double>;

impl sake_raster::geom::Component for Double {
    fn plus(self, other: Double) -> Double {
        self + other
    }

    fn minus(self, other: Double) -> Double {
        self - other
    }

    fn product(self, other: Double) -> Double {
        self * other
    }

    fn negated(self) -> Double {
        -self
    }
}

/// 倍精度の向きの、原点と比べ方と移し方。
pub trait Directed: Sized {
    /// 原点。
    const NONE: Self;
    /// 同じ点か。
    fn meets(self, other: Self) -> bool;
    /// 単精度の点。
    fn point(self) -> Point;
    /// 点 `point` を行列 `matrix` で、倍精度で移した点。直線の端に使う。
    fn straight(matrix: Matrix, point: Point) -> Self;
    /// 点 `point` を行列 `matrix` で、単精度で移した点。曲線の点に使う。
    fn bent(matrix: Matrix, point: Point) -> Self;
}

impl Directed for Way {
    /// 原点。
    const NONE: Way = Way { x: Double::ZERO, y: Double::ZERO };

    /// 同じ点か。
    fn meets(self, other: Way) -> bool {
        self.x.equals(other.x) && self.y.equals(other.y)
    }

    /// 単精度の点。
    ///
    /// # 契約
    /// - 後: 最も近い単精度の数の点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn point(self) -> Point {
        [self.x.real(), self.y.real()]
    }

    /// 点 `point` を行列 `matrix` で、倍精度で移した点。直線の端に使う。
    ///
    /// # 契約
    /// - 後: 行列を掛けて移動を足した点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn straight(matrix: Matrix, point: Point) -> Way {
        let ([xx, xy, yx, yy, dx, dy], [x, y]) = (matrix.map(Double::of), point.map(Double::of));
        Way { x: (xx * x + yx * y) + dx, y: (xy * x + yy * y) + dy }
    }

    /// 点 `point` を行列 `matrix` で、単精度で移した点。曲線の点に使う。
    ///
    /// # 契約
    /// - 後: [`moved`] の点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn bent(matrix: Matrix, point: Point) -> Way {
        let [x, y] = moved(matrix, point).map(Double::of);
        Way { x, y }
    }
}
